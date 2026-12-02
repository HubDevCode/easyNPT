//! NAT statico, dinamico (pool) e PAT (overload), lato "inside source".

use crate::device::DeviceId;
use crate::packet::{Ipv4Packet, L4};
use crate::sim::Network;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum NatSide {
    #[default]
    None,
    Inside,
    Outside,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct NatStatic {
    pub local: Ipv4Addr,
    pub global: Ipv4Addr,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct NatPool {
    pub name: String,
    pub start: Ipv4Addr,
    pub end: Ipv4Addr,
    pub prefix: u8,
}

impl NatPool {
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        (u32::from(self.start)..=u32::from(self.end)).contains(&u32::from(ip))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum NatTarget {
    Pool(String),
    Interface(String),
}

/// `ip nat inside source list ACL {pool NOME | interface IF} [overload]`
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct NatRule {
    pub acl: String,
    pub target: NatTarget,
    pub overload: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct NatConfig {
    pub statics: Vec<NatStatic>,
    pub pools: Vec<NatPool>,
    pub rules: Vec<NatRule>,
}

impl NatConfig {
    pub fn is_empty(&self) -> bool {
        self.statics.is_empty() && self.pools.is_empty() && self.rules.is_empty()
    }
}

/// Traduzione attiva (tabella `show ip nat translations`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NatEntry {
    /// 1 = ICMP, 17 = UDP.
    pub proto: u8,
    pub local: Ipv4Addr,
    pub local_port: u16,
    pub global: Ipv4Addr,
    pub global_port: u16,
    pub outside: Ipv4Addr,
}

/// (protocollo, porta sorgente, porta destinazione); per ICMP la "porta" è l'identificatore.
fn ports(p: &Ipv4Packet) -> (u8, u16, u16) {
    match &p.payload {
        L4::Icmp(i) => (1, i.id, i.id),
        L4::Udp(u) => (17, u.src_port, u.dst_port),
    }
}

fn set_src_port(p: &mut Ipv4Packet, port: u16) {
    match &mut p.payload {
        L4::Icmp(i) => i.id = port,
        L4::Udp(u) => u.src_port = port,
    }
}

fn set_dst_port(p: &mut Ipv4Packet, port: u16) {
    match &mut p.payload {
        L4::Icmp(i) => i.id = port,
        L4::Udp(u) => u.dst_port = port,
    }
}

impl Network {
    /// Traduce l'indirizzo sorgente di un pacchetto che va da un'interfaccia inside a una outside.
    /// `Ok(Some(testo))` se tradotto, `Ok(None)` se nessuna regola si applica, `Err` se va scartato.
    pub(crate) fn nat_outbound(&mut self, dev: DeviceId, in_if: usize, out_if: usize, p: &mut Ipv4Packet) -> Result<Option<String>, String> {
        let d = &self.devices[&dev];
        if d.interfaces[in_if].nat != NatSide::Inside || d.interfaces[out_if].nat != NatSide::Outside {
            return Ok(None);
        }
        let (proto, sport, _) = ports(p);
        let orig = format!("{}", p.src);
        if let Some(s) = d.nat.statics.iter().find(|s| s.local == p.src) {
            p.src = s.global;
            return Ok(Some(format!("NAT statico: {orig} → {}", s.global)));
        }
        if let Some(e) = d.state.nat_table.iter().find(|e| e.proto == proto && e.local == p.src && e.local_port == sport).copied() {
            p.src = e.global;
            set_src_port(p, e.global_port);
            return Ok(Some(format!("NAT: {orig}:{sport} → {}:{}", e.global, e.global_port)));
        }
        let rule = d.nat.rules.iter().find(|r| {
            d.acls.get(&r.acl).is_some_and(|a| if a.extended { a.check(p).0 } else { a.permits_source(p.src) })
        });
        let Some(rule) = rule.cloned() else { return Ok(None) };
        let used = |ip: Ipv4Addr, port: u16| d.state.nat_table.iter().any(|e| e.proto == proto && e.global == ip && e.global_port == port);
        let (global, gport) = match &rule.target {
            NatTarget::Interface(name) => {
                let ip = d
                    .iface_by_name(name)
                    .and_then(|i| d.interfaces[i].ip)
                    .ok_or_else(|| format!("NAT: l'interfaccia {name} non ha un indirizzo"))?
                    .addr;
                (ip, free_port(sport, |pt| used(ip, pt)).ok_or_else(|| format!("NAT: porte esaurite sull'indirizzo {ip}"))?)
            }
            NatTarget::Pool(name) => {
                let pool = d.nat.pools.iter().find(|pl| &pl.name == name).ok_or_else(|| format!("NAT: pool {name} inesistente"))?;
                if rule.overload {
                    (pool.start, free_port(sport, |pt| used(pool.start, pt)).ok_or_else(|| format!("NAT: porte esaurite nel pool {name}"))?)
                } else {
                    // NAT dinamico 1:1: lo stesso host riusa il suo indirizzo, altrimenti il primo libero.
                    let mine = d.state.nat_table.iter().find(|e| e.local == p.src && pool.contains(e.global)).map(|e| e.global);
                    let free = (u32::from(pool.start)..=u32::from(pool.end))
                        .map(Ipv4Addr::from)
                        .find(|ip| !d.state.nat_table.iter().any(|e| e.global == *ip) && !d.nat.statics.iter().any(|s| s.global == *ip));
                    match mine.or(free) {
                        Some(ip) => (ip, sport),
                        None => return Err(format!("NAT: pool {name} esaurito")),
                    }
                }
            }
        };
        let entry = NatEntry { proto, local: p.src, local_port: sport, global, global_port: gport, outside: p.dst };
        let table = &mut self.devices.get_mut(&dev).unwrap().state.nat_table;
        // Le traduzioni dinamiche non scadono a tempo: si tengono le più recenti.
        if table.len() >= MAX_NAT_ENTRIES {
            table.drain(..MAX_NAT_ENTRIES / 4);
        }
        table.push(entry);
        p.src = global;
        set_src_port(p, gport);
        Ok(Some(format!("NAT: {orig}:{sport} → {global}:{gport}")))
    }

    /// Traduce la destinazione di un pacchetto arrivato su un'interfaccia outside.
    pub(crate) fn nat_inbound(&mut self, dev: DeviceId, in_if: usize, p: &mut Ipv4Packet) -> Option<String> {
        let d = &self.devices[&dev];
        if d.interfaces[in_if].nat != NatSide::Outside {
            return None;
        }
        let (proto, _, dport) = ports(p);
        let orig = p.dst;
        if let Some(e) = d.state.nat_table.iter().find(|e| e.proto == proto && e.global == p.dst && e.global_port == dport) {
            p.dst = e.local;
            set_dst_port(p, e.local_port);
            return Some(format!("NAT inverso: {orig}:{dport} → {}:{}", e.local, e.local_port));
        }
        if let Some(s) = d.nat.statics.iter().find(|s| s.global == p.dst) {
            p.dst = s.local;
            return Some(format!("NAT statico inverso: {orig} → {}", s.local));
        }
        None
    }

    /// Il router risponde all'ARP per questo indirizzo globale (NAT statico o pool) sull'interfaccia outside?
    pub(crate) fn nat_answers_arp(&self, dev: DeviceId, iface: usize, ip: Ipv4Addr) -> bool {
        let d = &self.devices[&dev];
        d.interfaces[iface].nat == NatSide::Outside
            && (d.nat.statics.iter().any(|s| s.global == ip) || d.nat.pools.iter().any(|p| p.contains(ip)))
            && !d.owns_ip(ip)
    }
}

/// Massimo numero di traduzioni dinamiche per router.
const MAX_NAT_ENTRIES: usize = 4096;

/// Porta libera per il PAT: la stessa se disponibile, altrimenti la prima da 1024 in su.
fn free_port(want: u16, used: impl Fn(u16) -> bool) -> Option<u16> {
    if !used(want) {
        return Some(want);
    }
    (1024..=u16::MAX).find(|p| !used(*p))
}
