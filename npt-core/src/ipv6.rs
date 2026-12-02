//! IPv6: indirizzi link-local e globali, Neighbor Discovery, SLAAC, ICMPv6, inoltro.

use crate::addr::{solicited_node, Ipv6Cidr, Mac, ALL_NODES6, ALL_ROUTERS6};
use crate::device::{short_iface_name, DeviceId, PendingPacket6};
use crate::packet::*;
use crate::sim::{Endpoint, EventKind, Network, PingRecord, PingStatus, ARP_TIMEOUT_TICKS, DEFAULT_TTL_HOST, DEFAULT_TTL_ROUTER};
use std::net::Ipv6Addr;

impl Network {
    pub(crate) fn ping6(&mut self, src: DeviceId, dst: Ipv6Addr, ttl: Option<u8>) -> Result<usize, String> {
        let dev = self.devices.get(&src).ok_or("dispositivo inesistente")?;
        if !dev.kind.has_ip() {
            return Err(format!("{} non ha un indirizzo IP", dev.name));
        }
        self.ping_seq = self.ping_seq.wrapping_add(1);
        let seq = self.ping_seq;
        let id = src as u16;
        let hop = ttl.unwrap_or(if dev.kind.is_host() { DEFAULT_TTL_HOST } else { DEFAULT_TTL_ROUTER });
        let owns = dev.owns_ip6(dst);
        let route = dev.lookup_route6(dst);
        let name = dev.name.clone();
        let mut rec = PingRecord { src, dst: dst.into(), id, seq, sent_tick: self.tick, status: PingStatus::Pending, reply_from: None };
        let idx = self.pings.len();
        if owns {
            rec.status = PingStatus::Success { ticks: 0, ttl: hop };
            rec.reply_from = Some(dst.into());
            self.pings.push(rec);
            return Ok(idx);
        }
        let Some((iface, nh)) = route else {
            rec.status = PingStatus::Failed("nessuna rotta verso la destinazione".into());
            self.pings.push(rec);
            self.log(src, EventKind::Failure, format!("{name}: nessuna rotta IPv6 verso {dst}"), None);
            return Ok(idx);
        };
        self.pings.push(rec);
        let mut icmp = Icmp6Packet::new(Icmp6Kind::EchoRequest);
        icmp.id = id;
        icmp.seq = seq;
        let packet = Ipv6Packet { src: self.devices[&src].src_ip6(iface, dst), dst, hop_limit: hop, payload: icmp };
        let pdu = self.new_pdu();
        self.log(src, EventKind::Created, format!("ICMPv6 Echo Request verso {dst}"), None);
        self.transmit_ip6(src, iface, nh, packet, pdu);
        Ok(idx)
    }

    /// Invia un pacchetto IPv6 generato localmente (sorgente :: = scelta automatica).
    pub(crate) fn send_ip6(&mut self, dev: DeviceId, mut packet: Ipv6Packet, pdu: u64) -> bool {
        match self.devices[&dev].lookup_route6(packet.dst) {
            Some((iface, nh)) => {
                if packet.src.is_unspecified() {
                    packet.src = self.devices[&dev].src_ip6(iface, packet.dst);
                }
                self.transmit_ip6(dev, iface, nh, packet, pdu);
                true
            }
            None => {
                self.log(dev, EventKind::Dropped, format!("nessuna rotta IPv6 verso {}", packet.dst), None);
                false
            }
        }
    }

    pub(crate) fn transmit_ip6(&mut self, dev_id: DeviceId, iface: usize, next_hop: Ipv6Addr, packet: Ipv6Packet, pdu: u64) {
        let dev = self.devices.get_mut(&dev_id).unwrap();
        if !dev.ipv6_active(iface) {
            let short = short_iface_name(&dev.interfaces[iface].name);
            self.log(dev_id, EventKind::Dropped, format!("IPv6 non attivo su {short}"), None);
            return;
        }
        let ifc = &dev.interfaces[iface];
        let src_mac = ifc.mac;
        let serial = dev.interfaces[dev.phys(iface)].is_serial();
        let known = if serial {
            Some(Mac::BROADCAST)
        } else if packet.dst.is_multicast() {
            Some(Mac::ipv6_multicast(packet.dst))
        } else {
            dev.state.nd_table.get(&next_hop).copied()
        };
        if let Some(dst_mac) = known {
            self.emit(dev_id, iface, Frame::new(pdu, src_mac, dst_mac, EtherPayload::Ipv6(packet)));
            return;
        }
        let asking = dev.state.pending6.iter().any(|p| p.next_hop == next_hop);
        let tick = self.tick;
        dev.state.pending6.push(PendingPacket6 { iface, next_hop, packet, pdu_id: pdu, since_tick: tick });
        if asking {
            return;
        }
        let src = dev.src_ip6(iface, next_hop);
        let group = solicited_node(next_hop);
        let mut ns = Icmp6Packet::new(Icmp6Kind::NeighborSolicitation);
        ns.target = Some(next_hop);
        ns.mac = Some(src_mac);
        let p = Ipv6Packet { src, dst: group, hop_limit: 255, payload: ns };
        let nd_pdu = self.new_pdu();
        let frame = Frame::new(nd_pdu, src_mac, Mac::ipv6_multicast(group), EtherPayload::Ipv6(p));
        self.log(dev_id, EventKind::Created, format!("MAC di {next_hop} sconosciuto: Neighbor Solicitation"), Some(&frame));
        self.emit(dev_id, iface, frame);
    }

    pub(crate) fn l3_receive6(&mut self, to: Endpoint, p: Ipv6Packet, frame: &Frame) {
        let dev = &self.devices[&to.device];
        if !dev.ipv6_active(to.iface) {
            self.log(to.device, EventKind::Dropped, "IPv6 non attivo su questa interfaccia".into(), Some(frame));
            return;
        }
        if crate::addr::is_link_local6(p.src) {
            self.devices.get_mut(&to.device).unwrap().state.ll_iface.insert(p.src, to.iface);
        }
        let dev = &self.devices[&to.device];
        let ifc = &dev.interfaces[to.iface];
        let my_groups = std::iter::once(ifc.link_local6()).chain(ifc.ipv6.iter().map(|c| c.addr)).map(solicited_node);
        let mine = dev.owns_ip6(p.dst)
            || p.dst == ALL_NODES6
            || (p.dst == ALL_ROUTERS6 && dev.kind.is_router())
            || my_groups.clone().any(|g| g == p.dst);
        if mine {
            self.local_deliver6(to, p, frame);
        } else if p.dst.is_multicast() {
            self.log(to.device, EventKind::Dropped, format!("multicast {} non per me", p.dst), Some(frame));
        } else if dev.kind.is_router() && dev.ipv6_routing {
            self.forward6(to, p, frame);
        } else if dev.kind.is_router() {
            self.log(to.device, EventKind::Dropped, "IPv6 non inoltrato: manca 'ipv6 unicast-routing'".into(), Some(frame));
        } else {
            self.log(to.device, EventKind::Dropped, format!("IPv6 {} non è mio", p.dst), Some(frame));
        }
    }

    fn local_deliver6(&mut self, to: Endpoint, p: Ipv6Packet, frame: &Frame) {
        let dev_id = to.device;
        let icmp = p.payload.clone();
        // Ogni messaggio NDP con l'opzione "link-layer address" aggiorna la neighbor cache.
        let learned = match icmp.kind {
            Icmp6Kind::NeighborAdvertisement => icmp.target.zip(icmp.mac),
            Icmp6Kind::NeighborSolicitation | Icmp6Kind::RouterAdvertisement | Icmp6Kind::RouterSolicitation => {
                icmp.mac.filter(|_| !p.src.is_unspecified()).map(|m| (p.src, m))
            }
            _ => None,
        };
        if let Some((ip, mac)) = learned {
            self.devices.get_mut(&dev_id).unwrap().state.nd_table.insert(ip, mac);
        }
        match icmp.kind {
            Icmp6Kind::EchoRequest => {
                self.log(dev_id, EventKind::Received, format!("ICMPv6 Echo Request da {}", p.src), Some(frame));
                if p.dst.is_multicast() {
                    return;
                }
                let ttl = if self.devices[&dev_id].kind.is_host() { DEFAULT_TTL_HOST } else { DEFAULT_TTL_ROUTER };
                let mut r = Icmp6Packet::new(Icmp6Kind::EchoReply);
                r.id = icmp.id;
                r.seq = icmp.seq;
                let reply = Ipv6Packet { src: p.dst, dst: p.src, hop_limit: ttl, payload: r };
                let pdu = self.new_pdu();
                self.send_ip6(dev_id, reply, pdu);
            }
            Icmp6Kind::EchoReply => {
                let tick = self.tick;
                if let Some(rec) = self
                    .pings
                    .iter_mut()
                    .find(|r| r.src == dev_id && r.id == icmp.id && r.seq == icmp.seq && r.status == PingStatus::Pending)
                {
                    rec.status = PingStatus::Success { ticks: tick - rec.sent_tick, ttl: p.hop_limit };
                    rec.reply_from = Some(p.src.into());
                    self.log(dev_id, EventKind::Success, format!("Reply da {}: hop limit={}", p.src, p.hop_limit), Some(frame));
                }
            }
            Icmp6Kind::DestUnreachable => {
                self.fail_ping(dev_id, icmp.id, icmp.seq, "Destination host unreachable", Some(p.src.into()));
            }
            Icmp6Kind::TimeExceeded => {
                self.fail_ping(dev_id, icmp.id, icmp.seq, "TTL expired in transit", Some(p.src.into()));
            }
            Icmp6Kind::NeighborSolicitation => {
                let Some(target) = icmp.target else { return };
                let dev = &self.devices[&dev_id];
                let ifc = &dev.interfaces[to.iface];
                if ifc.link_local6() != target && !ifc.ipv6.iter().any(|c| c.addr == target) {
                    self.log(dev_id, EventKind::Dropped, format!("NS per {target}: non sono io"), Some(frame));
                    return;
                }
                let my_mac = ifc.mac;
                self.log(dev_id, EventKind::Received, format!("NS per {target}: rispondo con NA"), Some(frame));
                let mut na = Icmp6Packet::new(Icmp6Kind::NeighborAdvertisement);
                na.target = Some(target);
                na.mac = Some(my_mac);
                let reply = Ipv6Packet { src: target, dst: p.src, hop_limit: 255, payload: na };
                let dst_mac = icmp.mac.unwrap_or(Mac::BROADCAST);
                self.emit(dev_id, to.iface, Frame::new(frame.pdu_id, my_mac, dst_mac, EtherPayload::Ipv6(reply)));
                self.flush_pending6(dev_id, p.src);
            }
            Icmp6Kind::NeighborAdvertisement => {
                let target = icmp.target.unwrap_or(p.src);
                self.log(dev_id, EventKind::Received, format!("NDP: {target} è {}", icmp.mac.unwrap_or(Mac::ZERO)), Some(frame));
                self.flush_pending6(dev_id, target);
            }
            Icmp6Kind::RouterSolicitation => {
                let dev = &self.devices[&dev_id];
                if dev.kind.is_router() && dev.ipv6_routing {
                    self.log(dev_id, EventKind::Received, "Router Solicitation: invio Router Advertisement".into(), Some(frame));
                    self.send_ra(dev_id, to.iface);
                } else {
                    self.log(dev_id, EventKind::Dropped, "Router Solicitation ignorata".into(), Some(frame));
                }
            }
            Icmp6Kind::RouterAdvertisement => self.slaac_apply(to, p, frame),
        }
    }

    /// Router Advertisement con i prefissi /64 dell'interfaccia.
    fn send_ra(&mut self, dev_id: DeviceId, iface: usize) {
        let pdu = self.new_pdu();
        let ifc = &self.devices[&dev_id].interfaces[iface];
        let mut ra = Icmp6Packet::new(Icmp6Kind::RouterAdvertisement);
        ra.mac = Some(ifc.mac);
        ra.prefixes = ifc.ipv6.iter().map(|c| c.as_network()).collect();
        let p = Ipv6Packet { src: ifc.link_local6(), dst: ALL_NODES6, hop_limit: 255, payload: ra };
        let frame = Frame::new(pdu, ifc.mac, Mac::ipv6_multicast(ALL_NODES6), EtherPayload::Ipv6(p));
        self.emit(dev_id, iface, frame);
    }

    fn slaac_apply(&mut self, to: Endpoint, p: Ipv6Packet, frame: &Frame) {
        let dev = self.devices.get_mut(&to.device).unwrap();
        if !dev.kind.is_host() || !dev.interfaces[to.iface].ipv6_autoconfig {
            self.log(to.device, EventKind::Received, "Router Advertisement (configurazione automatica spenta)".into(), Some(frame));
            return;
        }
        let mac = dev.interfaces[to.iface].mac;
        let mut got = Vec::new();
        for pfx in p.payload.prefixes.iter().filter(|x| x.prefix == 64) {
            let addr = pfx.with_eui64(mac);
            let ifc = &mut dev.interfaces[to.iface];
            if !ifc.ipv6.iter().any(|c| c.addr == addr.addr) {
                ifc.ipv6.push(addr);
            }
            got.push(addr.to_string());
        }
        dev.ipv6_gateway = Some(p.src);
        let info = if got.is_empty() {
            "SLAAC: nessun prefisso /64 annunciato".to_string()
        } else {
            format!("SLAAC: indirizzo {} , gateway {}", got.join(", "), p.src)
        };
        self.log(to.device, EventKind::Success, info, Some(frame));
    }

    /// Avvia la configurazione automatica IPv6 (SLAAC): invia una Router Solicitation.
    pub fn ipv6_autoconfig(&mut self, dev_id: DeviceId, iface: usize) {
        self.update_wireless();
        let pdu = self.new_pdu();
        let dev = self.devices.get_mut(&dev_id).unwrap();
        let ifc = &mut dev.interfaces[iface];
        ifc.ipv6_autoconfig = true;
        ifc.ipv6.clear();
        dev.ipv6_gateway = None;
        let ifc = &dev.interfaces[iface];
        let mut rs = Icmp6Packet::new(Icmp6Kind::RouterSolicitation);
        rs.mac = Some(ifc.mac);
        let p = Ipv6Packet { src: ifc.link_local6(), dst: ALL_ROUTERS6, hop_limit: 255, payload: rs };
        let frame = Frame::new(pdu, ifc.mac, Mac::ipv6_multicast(ALL_ROUTERS6), EtherPayload::Ipv6(p));
        self.log(dev_id, EventKind::Created, "IPv6 automatico: Router Solicitation".into(), Some(&frame));
        self.emit(dev_id, iface, frame);
    }

    fn forward6(&mut self, from: Endpoint, mut p: Ipv6Packet, frame: &Frame) {
        if crate::addr::is_link_local6(p.dst) || crate::addr::is_link_local6(p.src) {
            self.log(from.device, EventKind::Dropped, "gli indirizzi link-local non vengono instradati".into(), Some(frame));
            return;
        }
        if p.hop_limit <= 1 {
            self.log(from.device, EventKind::Dropped, "hop limit scaduto".into(), Some(frame));
            self.icmp6_error(from, &p, Icmp6Kind::TimeExceeded);
            return;
        }
        p.hop_limit -= 1;
        match self.devices[&from.device].lookup_route6(p.dst) {
            Some((iface, nh)) => {
                let short = short_iface_name(&self.devices[&from.device].interfaces[iface].name);
                self.log(from.device, EventKind::Received, format!("instrada {} via {short} (next hop {nh})", p.dst), Some(frame));
                self.transmit_ip6(from.device, iface, nh, p, frame.pdu_id);
            }
            None => {
                self.log(from.device, EventKind::Dropped, format!("nessuna rotta IPv6 verso {}", p.dst), Some(frame));
                self.icmp6_error(from, &p, Icmp6Kind::DestUnreachable);
            }
        }
    }

    fn icmp6_error(&mut self, at: Endpoint, original: &Ipv6Packet, kind: Icmp6Kind) {
        let o = &original.payload;
        if o.kind.is_error() || o.kind.is_ndp() {
            return;
        }
        let mut e = Icmp6Packet::new(kind);
        e.id = o.id;
        e.seq = o.seq;
        let src = self.devices[&at.device].src_ip6(at.iface, original.src);
        let err = Ipv6Packet { src, dst: original.src, hop_limit: DEFAULT_TTL_ROUTER, payload: e };
        let pdu = self.new_pdu();
        self.send_ip6(at.device, err, pdu);
    }

    fn flush_pending6(&mut self, dev_id: DeviceId, resolved: Ipv6Addr) {
        let dev = self.devices.get_mut(&dev_id).unwrap();
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut dev.state.pending6).into_iter().partition(|p| p.next_hop == resolved);
        dev.state.pending6 = rest;
        for p in ready {
            self.transmit_ip6(dev_id, p.iface, p.next_hop, p.packet, p.pdu_id);
        }
    }

    pub(crate) fn expire_pending_nd(&mut self) {
        let now = self.tick;
        let mut expired = Vec::new();
        for d in self.devices.values_mut() {
            let (old, keep): (Vec<_>, Vec<_>) =
                std::mem::take(&mut d.state.pending6).into_iter().partition(|p| now.saturating_sub(p.since_tick) > ARP_TIMEOUT_TICKS);
            d.state.pending6 = keep;
            expired.extend(old.into_iter().map(|p| (d.id, p)));
        }
        for (dev, p) in expired {
            self.log(dev, EventKind::Dropped, format!("Neighbor Solicitation per {} senza risposta", p.next_hop), None);
            let i = &p.packet.payload;
            if i.kind == Icmp6Kind::EchoRequest && self.devices[&dev].owns_ip6(p.packet.src) {
                self.fail_ping(dev, i.id, i.seq, "Destination host unreachable", None);
            }
        }
    }
}

/// Interpreta `2001:db8::1/64`; con `eui64` l'identificatore viene dal MAC.
pub fn parse_ipv6_cidr(s: &str, eui64: Option<Mac>) -> Result<Ipv6Cidr, String> {
    let c: Ipv6Cidr = s.parse()?;
    if c.addr.is_multicast() || c.addr.is_unspecified() {
        return Err(format!("{} non è un indirizzo assegnabile", c.addr));
    }
    Ok(match eui64 {
        Some(mac) => c.with_eui64(mac),
        None => c,
    })
}
