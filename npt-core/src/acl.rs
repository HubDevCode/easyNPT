//! Access Control List standard ed estese (numerate e con nome).

use crate::packet::{Ipv4Packet, L4};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AclProto {
    Ip,
    Icmp,
    Tcp,
    Udp,
}

impl AclProto {
    pub fn name(&self) -> &'static str {
        match self {
            AclProto::Ip => "ip",
            AclProto::Icmp => "icmp",
            AclProto::Tcp => "tcp",
            AclProto::Udp => "udp",
        }
    }
}

/// Indirizzo con wildcard mask (bit a 1 = "non importa").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AddrMatch {
    pub addr: Ipv4Addr,
    pub wildcard: u32,
}

impl AddrMatch {
    pub const ANY: AddrMatch = AddrMatch { addr: Ipv4Addr::UNSPECIFIED, wildcard: u32::MAX };

    pub fn host(ip: Ipv4Addr) -> Self {
        Self { addr: ip, wildcard: 0 }
    }

    pub fn matches(&self, ip: Ipv4Addr) -> bool {
        (u32::from(ip) & !self.wildcard) == (u32::from(self.addr) & !self.wildcard)
    }
}

impl fmt::Display for AddrMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.wildcard {
            u32::MAX => write!(f, "any"),
            0 => write!(f, "host {}", self.addr),
            w => write!(f, "{} {}", self.addr, Ipv4Addr::from(w)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PortOp {
    Eq,
    Neq,
    Lt,
    Gt,
    Range,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PortMatch {
    pub op: PortOp,
    pub a: u16,
    pub b: u16,
}

impl PortMatch {
    pub fn matches(&self, p: u16) -> bool {
        match self.op {
            PortOp::Eq => p == self.a,
            PortOp::Neq => p != self.a,
            PortOp::Lt => p < self.a,
            PortOp::Gt => p > self.a,
            PortOp::Range => (self.a..=self.b).contains(&p),
        }
    }
}

impl fmt::Display for PortMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.op {
            PortOp::Eq => write!(f, "eq {}", port_name(self.a)),
            PortOp::Neq => write!(f, "neq {}", port_name(self.a)),
            PortOp::Lt => write!(f, "lt {}", port_name(self.a)),
            PortOp::Gt => write!(f, "gt {}", port_name(self.a)),
            PortOp::Range => write!(f, "range {} {}", port_name(self.a), port_name(self.b)),
        }
    }
}

const PORT_NAMES: [(&str, u16); 14] = [
    ("ftp", 21),
    ("ssh", 22),
    ("telnet", 23),
    ("smtp", 25),
    ("domain", 53),
    ("bootps", 67),
    ("bootpc", 68),
    ("tftp", 69),
    ("www", 80),
    ("pop3", 110),
    ("ntp", 123),
    ("snmp", 161),
    ("https", 443),
    ("rip", 520),
];

fn port_name(p: u16) -> String {
    PORT_NAMES.iter().find(|(_, n)| *n == p).map(|(s, _)| s.to_string()).unwrap_or_else(|| p.to_string())
}

fn parse_port(s: &str) -> Result<u16, String> {
    let l = s.to_ascii_lowercase();
    if let Some((_, n)) = PORT_NAMES.iter().find(|(name, _)| *name == l) {
        return Ok(*n);
    }
    s.parse().map_err(|_| format!("porta non valida: {s}"))
}

const ICMP_TYPES: [(&str, u8); 4] = [("echo-reply", 0), ("unreachable", 3), ("echo", 8), ("time-exceeded", 11)];

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AclRule {
    pub permit: bool,
    pub proto: AclProto,
    pub src: AddrMatch,
    pub dst: AddrMatch,
    #[serde(default)]
    pub src_port: Option<PortMatch>,
    #[serde(default)]
    pub dst_port: Option<PortMatch>,
    #[serde(default)]
    pub icmp_type: Option<u8>,
    /// Riga di commento (`remark`): non filtra nulla.
    #[serde(default)]
    pub remark: Option<String>,
    /// Numero di sequenza (10, 20, …); 0 nei file vecchi = posizione × 10.
    #[serde(default)]
    pub seq: u32,
}

impl AclRule {
    pub fn matches(&self, p: &Ipv4Packet) -> bool {
        if self.remark.is_some() {
            return false;
        }
        let proto_ok = match self.proto {
            AclProto::Ip => true,
            AclProto::Icmp => matches!(p.payload, L4::Icmp(_)),
            AclProto::Udp => matches!(p.payload, L4::Udp(_)),
            // Nel simulatore non c'è ancora traffico TCP.
            AclProto::Tcp => false,
        };
        if !proto_ok || !self.src.matches(p.src) || !self.dst.matches(p.dst) {
            return false;
        }
        match &p.payload {
            L4::Udp(u) => {
                self.src_port.is_none_or(|m| m.matches(u.src_port)) && self.dst_port.is_none_or(|m| m.matches(u.dst_port))
            }
            L4::Icmp(i) => self.icmp_type.is_none_or(|t| t == i.kind.type_code().0),
        }
    }

    /// Testo della regola come in IOS (senza il numero dell'ACL).
    pub fn text(&self, extended: bool) -> String {
        if let Some(r) = &self.remark {
            return format!("remark {r}");
        }
        let action = if self.permit { "permit" } else { "deny" };
        if !extended {
            return format!("{action} {}", self.src);
        }
        let mut s = format!("{action} {} {}", self.proto.name(), self.src);
        if let Some(p) = self.src_port {
            s += &format!(" {p}");
        }
        s += &format!(" {}", self.dst);
        if let Some(p) = self.dst_port {
            s += &format!(" {p}");
        }
        if let Some(t) = self.icmp_type {
            let name = ICMP_TYPES.iter().find(|(_, n)| *n == t).map(|(s, _)| s.to_string()).unwrap_or(t.to_string());
            s += &format!(" {name}");
        }
        s
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Acl {
    pub extended: bool,
    pub rules: Vec<AclRule>,
}

impl Acl {
    /// Numero di sequenza della regola in posizione `i`.
    pub fn seq(&self, i: usize) -> u32 {
        match self.rules.get(i).map(|r| r.seq) {
            Some(s) if s > 0 => s,
            _ => (i as u32 + 1) * 10,
        }
    }

    /// Dà un numero di sequenza esplicito a tutte le regole (file vecchi).
    fn normalize(&mut self) {
        for i in 0..self.rules.len() {
            let s = self.seq(i);
            self.rules[i].seq = s;
        }
    }

    /// Inserisce una regola nella posizione data dal numero di sequenza
    /// (senza numero: in fondo, con l'ultimo numero + 10).
    pub fn insert(&mut self, seq: Option<u32>, mut rule: AclRule) -> Result<(), String> {
        self.normalize();
        let last = self.rules.last().map_or(0, |r| r.seq);
        let seq = seq.unwrap_or(last + 10);
        if seq == 0 {
            return Err("% Numero di sequenza non valido".into());
        }
        if self.rules.iter().any(|r| r.seq == seq) {
            return Err(format!("% Esiste già una regola con numero di sequenza {seq}"));
        }
        rule.seq = seq;
        let pos = self.rules.iter().position(|r| r.seq > seq).unwrap_or(self.rules.len());
        self.rules.insert(pos, rule);
        Ok(())
    }

    /// Elimina la regola con quel numero di sequenza.
    pub fn remove_seq(&mut self, seq: u32) -> bool {
        self.normalize();
        let before = self.rules.len();
        self.rules.retain(|r| r.seq != seq);
        self.rules.len() != before
    }

    /// Un'ACL senza regole (i remark non contano) lascia passare tutto, come in IOS.
    pub fn is_empty(&self) -> bool {
        self.rules.iter().all(|r| r.remark.is_some())
    }

    /// Prima regola che corrisponde: (permesso, indice). Senza corrispondenze: "deny any" implicito.
    pub fn check(&self, p: &Ipv4Packet) -> (bool, Option<usize>) {
        match self.rules.iter().position(|r| r.matches(p)) {
            Some(i) => (self.rules[i].permit, Some(i)),
            None => (false, None),
        }
    }

    /// Per le ACL standard (usate anche dal NAT): l'indirizzo sorgente è permesso?
    pub fn permits_source(&self, ip: Ipv4Addr) -> bool {
        self.rules.iter().find(|r| r.remark.is_none() && r.src.matches(ip)).is_some_and(|r| r.permit)
    }
}

/// Tipo di un'ACL numerata: `Some(false)` standard, `Some(true)` estesa.
pub fn numbered_kind(name: &str) -> Option<bool> {
    let n: u32 = name.parse().ok()?;
    match n {
        1..=99 | 1300..=1999 => Some(false),
        100..=199 | 2000..=2699 => Some(true),
        _ => None,
    }
}

/// Legge `any`, `host A` o `A W` a partire da `t[*i]`.
fn parse_addr(t: &[&str], i: &mut usize, standard: bool) -> Result<AddrMatch, String> {
    let tok = t.get(*i).ok_or("% Incomplete command.")?;
    *i += 1;
    if tok.eq_ignore_ascii_case("any") {
        return Ok(AddrMatch::ANY);
    }
    if tok.eq_ignore_ascii_case("host") {
        let a = t.get(*i).ok_or("% Incomplete command.")?;
        *i += 1;
        return Ok(AddrMatch::host(a.parse().map_err(|_| format!("% Invalid IP address: {a}"))?));
    }
    let addr: Ipv4Addr = tok.parse().map_err(|_| format!("% Invalid input: {tok}"))?;
    // Nelle ACL standard la wildcard è facoltativa (predefinita 0.0.0.0).
    match t.get(*i).and_then(|w| w.parse::<Ipv4Addr>().ok()) {
        Some(w) => {
            *i += 1;
            let w = u32::from(w);
            Ok(AddrMatch { addr: Ipv4Addr::from(u32::from(addr) & !w), wildcard: w })
        }
        None if standard => Ok(AddrMatch::host(addr)),
        None => Err("% Manca la wildcard mask (es. 192.168.1.0 0.0.0.255)".into()),
    }
}

fn parse_port_match(t: &[&str], i: &mut usize) -> Result<Option<PortMatch>, String> {
    let Some(op) = t.get(*i).map(|o| o.to_ascii_lowercase()) else { return Ok(None) };
    let op = match op.as_str() {
        "eq" => PortOp::Eq,
        "neq" => PortOp::Neq,
        "lt" => PortOp::Lt,
        "gt" => PortOp::Gt,
        "range" => PortOp::Range,
        _ => return Ok(None),
    };
    let a = parse_port(t.get(*i + 1).ok_or("% Incomplete command.")?)?;
    *i += 2;
    let b = if op == PortOp::Range {
        let b = parse_port(t.get(*i).ok_or("% Incomplete command.")?)?;
        *i += 1;
        b
    } else {
        a
    };
    Ok(Some(PortMatch { op, a, b }))
}

/// Interpreta una regola a partire da `permit|deny|remark ...`.
pub fn parse_rule(extended: bool, t: &[&str]) -> Result<AclRule, String> {
    let action = t.first().ok_or("% Incomplete command.")?.to_ascii_lowercase();
    if "remark".starts_with(&action) && action.len() >= 3 {
        return Ok(AclRule {
            permit: true,
            proto: AclProto::Ip,
            src: AddrMatch::ANY,
            dst: AddrMatch::ANY,
            src_port: None,
            dst_port: None,
            icmp_type: None,
            remark: Some(t[1..].join(" ")),
            seq: 0,
        });
    }
    let permit = match action.as_str() {
        a if "permit".starts_with(a) && a.len() >= 2 => true,
        a if "deny".starts_with(a) && a.len() >= 1 => false,
        _ => return Err("% Invalid input detected.".into()),
    };
    let mut i = 1;
    if !extended {
        let src = parse_addr(t, &mut i, true)?;
        return Ok(AclRule { permit, proto: AclProto::Ip, src, dst: AddrMatch::ANY, src_port: None, dst_port: None, icmp_type: None, remark: None, seq: 0 });
    }
    let proto = match t.get(i).ok_or("% Incomplete command.")?.to_ascii_lowercase().as_str() {
        "ip" => AclProto::Ip,
        "icmp" => AclProto::Icmp,
        "tcp" => AclProto::Tcp,
        "udp" => AclProto::Udp,
        p => return Err(format!("% Protocollo non supportato: {p} (usa ip, icmp, tcp, udp)")),
    };
    i += 1;
    let src = parse_addr(t, &mut i, false)?;
    let ports = matches!(proto, AclProto::Tcp | AclProto::Udp);
    let src_port = if ports { parse_port_match(t, &mut i)? } else { None };
    let dst = parse_addr(t, &mut i, false)?;
    let dst_port = if ports { parse_port_match(t, &mut i)? } else { None };
    let mut icmp_type = None;
    if let Some(x) = t.get(i) {
        let x = x.to_ascii_lowercase();
        if proto == AclProto::Icmp {
            if let Some((_, n)) = ICMP_TYPES.iter().find(|(name, _)| *name == x) {
                icmp_type = Some(*n);
                i += 1;
            } else if let Ok(n) = x.parse::<u8>() {
                icmp_type = Some(n);
                i += 1;
            }
        }
    }
    if let Some(x) = t.get(i) {
        if !matches!(x.to_ascii_lowercase().as_str(), "log" | "established") {
            return Err(format!("% Invalid input detected at '{x}'"));
        }
    }
    Ok(AclRule { permit, proto, src, dst, src_port, dst_port, icmp_type, remark: None, seq: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::*;

    fn icmp(src: &str, dst: &str) -> Ipv4Packet {
        Ipv4Packet {
            src: src.parse().unwrap(),
            dst: dst.parse().unwrap(),
            ttl: 64,
            payload: L4::Icmp(IcmpPacket { kind: IcmpKind::EchoRequest, id: 1, seq: 1 }),
        }
    }

    #[test]
    fn standard_and_extended_rules() {
        let r = parse_rule(false, &["deny", "192.168.1.0", "0.0.0.255"]).unwrap();
        assert!(r.matches(&icmp("192.168.1.7", "8.8.8.8")));
        assert!(!r.matches(&icmp("192.168.2.7", "8.8.8.8")));
        assert_eq!(r.text(false), "deny 192.168.1.0 0.0.0.255");

        let r = parse_rule(true, &["permit", "icmp", "host", "10.0.0.1", "any", "echo"]).unwrap();
        assert!(r.matches(&icmp("10.0.0.1", "1.2.3.4")));
        assert_eq!(r.text(true), "permit icmp host 10.0.0.1 any echo");

        let r = parse_rule(true, &["deny", "udp", "any", "any", "eq", "domain"]).unwrap();
        assert_eq!(r.dst_port, Some(PortMatch { op: PortOp::Eq, a: 53, b: 53 }));
        assert!(parse_rule(true, &["permit", "ip", "10.0.0.0", "any"]).is_err());

        let acl = Acl { extended: true, rules: vec![parse_rule(true, &["permit", "icmp", "any", "any", "echo-reply"]).unwrap()] };
        assert_eq!(acl.check(&icmp("1.1.1.1", "2.2.2.2")), (false, None));
    }
}
