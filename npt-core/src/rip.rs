//! RIP (versione 1 e 2): routing dinamico distance-vector con hop count.
//!
//! Il simulatore non ha timer periodici: quando la configurazione o lo stato
//! delle interfacce dei router RIP cambia, le rotte imparate vengono azzerate
//! e ogni router invia un aggiornamento completo; chi impara qualcosa di nuovo
//! manda a sua volta un "triggered update", finché la rete converge.

use crate::addr::{classful_network, Ipv4Cidr, Mac, RIP_GROUP};
use crate::device::{DeviceId, RipRoute};
use crate::packet::*;
use crate::sim::{Endpoint, EventKind, Network};
use crate::device::short_iface_name;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::net::Ipv4Addr;

pub const RIP_INFINITY: u8 = 16;

impl Network {
    fn rip_signature(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for d in self.devices.values().filter(|d| d.kind.is_router()) {
            let Some(rip) = &d.rip else { continue };
            d.id.hash(&mut h);
            format!("{rip:?}").hash(&mut h);
            if rip.redistribute_static {
                format!("{:?}", d.static_routes).hash(&mut h);
            }
            for (i, ifc) in d.interfaces.iter().enumerate() {
                (ifc.ip, ifc.enabled, self.port_status(Endpoint { device: d.id, iface: i }).1).hash(&mut h);
            }
        }
        h.finish() | 1
    }

    /// Fa ripartire RIP se la configurazione è cambiata. `true` se ha inviato aggiornamenti.
    pub(crate) fn rip_check(&mut self) -> bool {
        let sig = self.rip_signature();
        if sig == self.rip_sig {
            return false;
        }
        self.rip_sig = sig;
        for d in self.devices.values_mut() {
            d.state.rip_routes.clear();
        }
        let routers: Vec<DeviceId> = self.devices.values().filter(|d| d.kind.is_router() && d.rip.is_some()).map(|d| d.id).collect();
        let mut sent = false;
        for r in routers {
            sent |= self.rip_send_updates(r);
        }
        sent
    }

    /// Interfacce operative su cui RIP è attivo (coperte da un `network`).
    pub fn rip_interfaces(&self, dev: DeviceId) -> Vec<usize> {
        let d = &self.devices[&dev];
        let Some(rip) = &d.rip else { return vec![] };
        (0..d.interfaces.len())
            .filter(|i| d.iface_up(*i) && d.interfaces[*i].ip.is_some_and(|c| rip.covers(c.addr)))
            .collect()
    }

    /// Invia un RIP Response su ogni interfaccia RIP non passiva.
    fn rip_send_updates(&mut self, dev: DeviceId) -> bool {
        let ifaces = self.rip_interfaces(dev);
        let d = &self.devices[&dev];
        let Some(rip) = d.rip.clone() else { return false };
        let version = rip.send_version();
        let mut out_msgs = Vec::new();
        for &out in &ifaces {
            let ifc = &d.interfaces[out];
            if rip.passive.iter().any(|p| p.eq_ignore_ascii_case(&ifc.name)) {
                continue;
            }
            let out_ip = ifc.ip.unwrap();
            let out_major = classful_network(out_ip.addr);
            let mut entries: Vec<RipEntry> = Vec::new();
            let mut add = |net: Ipv4Cidr, metric: u8| {
                // Auto-summary (sempre attivo in RIPv1): al confine di una rete classful si annuncia la rete intera.
                let summarize = (rip.auto_summary || version == 1) && net.prefix > 0 && classful_network(net.addr) != out_major;
                let net = if summarize { classful_network(net.addr) } else { net };
                match entries.iter_mut().find(|e| e.network == net) {
                    Some(e) => e.metric = e.metric.min(metric),
                    None => entries.push(RipEntry { network: net, metric }),
                }
            };
            for &i in &ifaces {
                if i != out {
                    add(d.interfaces[i].ip.unwrap().as_network(), 1);
                }
            }
            // Split horizon: non si annuncia una rotta sull'interfaccia da cui è stata imparata.
            for r in &d.state.rip_routes {
                if r.iface != out {
                    add(r.network, (r.metric + 1).min(RIP_INFINITY));
                }
            }
            if rip.redistribute_connected {
                for r in d.connected_routes().iter().filter(|r| r.kind == crate::device::RouteKind::Connected) {
                    add(r.network, 1);
                }
            }
            if rip.redistribute_static {
                for r in d.routing_table().iter().filter(|r| r.kind == crate::device::RouteKind::Static) {
                    add(r.network, 1);
                }
            }
            if rip.default_originate {
                add(Ipv4Cidr::new(Ipv4Addr::UNSPECIFIED, 0), 1);
            }
            entries.retain(|e| e.metric < RIP_INFINITY);
            if !entries.is_empty() {
                out_msgs.push((out, out_ip.addr, ifc.mac, entries));
            }
        }
        let sent = !out_msgs.is_empty();
        for (out, src, mac, entries) in out_msgs {
            let n = entries.len();
            let packet = Ipv4Packet {
                src,
                dst: RIP_GROUP,
                ttl: 1,
                payload: L4::Udp(UdpDatagram {
                    src_port: PORT_RIP,
                    dst_port: PORT_RIP,
                    payload: AppData::Rip(RipMessage { version, entries }),
                }),
            };
            let pdu = self.new_pdu();
            let frame = Frame::new(pdu, mac, Mac::ipv4_multicast(RIP_GROUP), EtherPayload::Ipv4(packet));
            let short = short_iface_name(&self.devices[&dev].interfaces[out].name);
            self.log(dev, EventKind::Created, format!("RIPv{version}: annuncia {n} reti su {short}"), Some(&frame));
            self.emit(dev, out, frame);
        }
        sent
    }

    pub(crate) fn rip_receive(&mut self, to: Endpoint, src: Ipv4Addr, msg: RipMessage, frame: &Frame) {
        let d = &self.devices[&to.device];
        let Some(rip) = d.rip.clone() else {
            self.log(to.device, EventKind::Dropped, "RIP non configurato".into(), Some(frame));
            return;
        };
        let Some(ip) = d.interfaces[to.iface].ip.filter(|c| rip.covers(c.addr)) else {
            self.log(to.device, EventKind::Dropped, "RIP non attivo su questa interfaccia".into(), Some(frame));
            return;
        };
        if !rip.accepts(msg.version) {
            let v = rip.version.unwrap_or(0);
            self.log(to.device, EventKind::Dropped, format!("RIPv{} ignorato: configurato version {v}", msg.version), Some(frame));
            return;
        }
        if !ip.contains(src) {
            self.log(to.device, EventKind::Dropped, format!("RIP: il mittente {src} non è nella rete {}", ip.as_network()), Some(frame));
            return;
        }
        let connected = d.connected_routes();
        let dev = self.devices.get_mut(&to.device).unwrap();
        let mut changed = 0;
        for e in msg.entries {
            let metric = e.metric.min(RIP_INFINITY);
            if metric >= RIP_INFINITY || connected.iter().any(|c| c.network == e.network) {
                continue;
            }
            let new = RipRoute { network: e.network, next_hop: src, iface: to.iface, metric };
            match dev.state.rip_routes.iter_mut().find(|r| r.network == e.network) {
                Some(r) if r.next_hop == src => {
                    if r.metric != metric {
                        *r = new;
                        changed += 1;
                    }
                }
                Some(r) if metric < r.metric => {
                    *r = new;
                    changed += 1;
                }
                Some(_) => {}
                None => {
                    dev.state.rip_routes.push(new);
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            self.log(to.device, EventKind::Received, format!("RIP da {src}: {changed} rotte nuove o migliori"), Some(frame));
            self.rip_send_updates(to.device);
        } else {
            self.log(to.device, EventKind::Received, format!("RIP da {src}: nessuna novità"), Some(frame));
        }
    }
}
