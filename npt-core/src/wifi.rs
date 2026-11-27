//! Wi-Fi: associazione dei client agli access point e bridging radio ↔ cavo.

use crate::device::{DeviceId, DeviceKind, WIFI_RANGE};
use crate::packet::Frame;
use crate::sim::{Endpoint, EventKind, InFlight, Network};

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl Network {
    /// Access point a portata con SSID e chiave corrispondenti (il più vicino).
    pub fn best_ap_for(&self, client: DeviceId) -> Option<DeviceId> {
        let d = &self.devices[&client];
        let wi = d.wireless_iface()?;
        if !d.interfaces[wi].enabled {
            return None;
        }
        self.devices
            .values()
            .filter(|ap| ap.kind == DeviceKind::AccessPoint)
            .filter(|ap| ap.wireless_iface().is_some_and(|r| ap.interfaces[r].enabled))
            .filter(|ap| d.wifi.matches(&ap.wifi) && dist(ap.pos, d.pos) <= WIFI_RANGE)
            .min_by(|a, b| dist(a.pos, d.pos).total_cmp(&dist(b.pos, d.pos)))
            .map(|ap| ap.id)
    }

    /// Ricalcola le associazioni Wi-Fi. `true` se ha avviato traffico (es. DHCP del client).
    pub(crate) fn update_wireless(&mut self) -> bool {
        let clients: Vec<DeviceId> = self.devices.values().filter(|d| d.kind.is_wifi_client()).map(|d| d.id).collect();
        let mut changed = Vec::new();
        for c in clients {
            let best = self.best_ap_for(c);
            if best != self.devices[&c].state.assoc {
                changed.push((c, best));
            }
        }
        for &(c, best) in &changed {
            let d = self.devices.get_mut(&c).unwrap();
            let old = std::mem::replace(&mut d.state.assoc, best);
            let macs: Vec<_> = d.interfaces.iter().map(|i| i.mac).collect();
            if let Some(ap) = old.and_then(|o| self.devices.get_mut(&o)) {
                ap.state.wifi_table.retain(|m, _| !macs.contains(m));
            }
            let info = match best {
                Some(ap) => format!("Wi-Fi: associato a {} (SSID {})", self.device_name(ap), self.devices[&ap].wifi.ssid),
                None => "Wi-Fi: nessun access point raggiungibile".to_string(),
            };
            self.log(c, if best.is_some() { EventKind::Success } else { EventKind::Info }, info, None);
        }
        let mut sent = false;
        for (c, best) in changed {
            let d = &self.devices[&c];
            let Some(wi) = d.wireless_iface() else { continue };
            if best.is_some() && d.interfaces[wi].dhcp_client {
                self.dhcp_request(c, wi);
                sent = true;
            }
        }
        sent
    }

    /// Trasmissione via radio da un client al suo access point.
    pub(crate) fn emit_wireless(&mut self, dev: DeviceId, iface: usize, frame: Frame) {
        let d = &self.devices[&dev];
        if d.kind == DeviceKind::AccessPoint {
            // Le trasmissioni dell'AP verso i client passano da `radio_send`.
            return;
        }
        let Some(ap) = d.state.assoc else {
            self.log(dev, EventKind::Dropped, "Wi-Fi non associato a nessun access point".into(), Some(&frame));
            return;
        };
        let Some(radio) = self.devices.get(&ap).and_then(|a| a.wireless_iface()) else { return };
        let info = format!("Wi-Fi → {}", self.device_name(ap));
        self.log(dev, EventKind::Sent, info, Some(&frame));
        self.in_flight.push(InFlight { frame, link: None, from: Endpoint { device: dev, iface }, to: Endpoint { device: ap, iface: radio } });
    }

    fn radio_send(&mut self, ap: DeviceId, radio: usize, client: DeviceId, frame: Frame) {
        let Some(wi) = self.devices.get(&client).and_then(|c| c.wireless_iface()) else { return };
        let info = format!("Wi-Fi → {}", self.device_name(client));
        self.log(ap, EventKind::Sent, info, Some(&frame));
        self.in_flight.push(InFlight { frame, link: None, from: Endpoint { device: ap, iface: radio }, to: Endpoint { device: client, iface: wi } });
    }

    /// Client associati a un access point.
    pub fn ap_clients(&self, ap: DeviceId) -> Vec<DeviceId> {
        self.devices.values().filter(|d| d.state.assoc == Some(ap)).map(|d| d.id).collect()
    }

    /// Access point: bridge tra la porta cablata e la radio, con tabella MAC.
    pub(crate) fn ap_receive(&mut self, from: Endpoint, to: Endpoint, mut frame: Frame) {
        let ap = to.device;
        let d = &self.devices[&ap];
        let Some(radio) = d.wireless_iface() else { return };
        let wired: Vec<usize> =
            d.interfaces.iter().enumerate().filter(|(_, i)| i.is_cable_port() && i.link.is_some() && i.enabled).map(|(n, _)| n).collect();
        let clients = self.ap_clients(ap);
        frame.vlan = None;
        frame.hdlc = false;
        let d = self.devices.get_mut(&ap).unwrap();
        let known_client = d.state.wifi_table.get(&frame.dst).copied().filter(|c| clients.contains(c));
        let known_wired = d.state.mac_table.get(&(1, frame.dst)).copied();
        if to.iface == radio {
            d.state.wifi_table.insert(frame.src, from.device);
            if frame.dst.is_group() {
                self.log(ap, EventKind::Received, "Wi-Fi: broadcast, ripeto su cavo e radio".into(), Some(&frame));
                for p in wired {
                    self.emit_phys(ap, p, frame.clone());
                }
                for c in clients.into_iter().filter(|c| *c != from.device) {
                    self.radio_send(ap, radio, c, frame.clone());
                }
            } else if let Some(c) = known_client {
                self.log(ap, EventKind::Received, "Wi-Fi: destinatario wireless".into(), Some(&frame));
                self.radio_send(ap, radio, c, frame);
            } else {
                self.log(ap, EventKind::Received, "Wi-Fi → rete cablata".into(), Some(&frame));
                for p in wired {
                    self.emit_phys(ap, p, frame.clone());
                }
            }
        } else {
            if !frame.src.is_group() {
                d.state.mac_table.insert((1, frame.src), to.iface);
            }
            if let Some(c) = known_client {
                self.log(ap, EventKind::Received, "verso il client Wi-Fi".into(), Some(&frame));
                self.radio_send(ap, radio, c, frame);
            } else if known_wired == Some(to.iface) {
                self.log(ap, EventKind::Dropped, "destinazione sulla rete cablata: filtrato".into(), Some(&frame));
            } else {
                let why = if frame.dst.is_group() { "broadcast" } else { "MAC sconosciuto" };
                self.log(ap, EventKind::Received, format!("{why}: trasmetto via radio"), Some(&frame));
                for c in clients {
                    self.radio_send(ap, radio, c, frame.clone());
                }
            }
        }
    }
}
