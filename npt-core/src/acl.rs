//! Access Control List standard ed estese (numerate e con nome).

use crate::cli::{invalid_at, INCOMPLETE};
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
    /// Altri protocolli IP (gre, ospf, eigrp, esp, ahp o un numero 0-255):
    /// accettati come in IOS, ma nel simulatore non c'è traffico di questo tipo.
    Other(u8),
}

/// Protocolli con nome accettati nelle ACL estese, oltre a ip/icmp/tcp/udp.
pub const OTHER_PROTOCOLS: [(&str, u8); 5] = [("ahp", 51), ("eigrp", 88), ("esp", 50), ("gre", 47), ("ospf", 89)];

impl AclProto {
    pub fn name(&self) -> String {
        match self {
            AclProto::Ip => "ip".into(),
            AclProto::Icmp => "icmp".into(),
            AclProto::Tcp => "tcp".into(),
            AclProto::Udp => "udp".into(),
            AclProto::Other(n) => OTHER_PROTOCOLS.iter().find(|(_, p)| p == n).map(|(s, _)| s.to_string()).unwrap_or(n.to_string()),
        }
    }

    /// Interpreta il protocollo di una regola estesa (nome o numero).
    pub fn parse(s: &str) -> Option<AclProto> {
        let l = s.to_ascii_lowercase();
        let n = match l.as_str() {
            "ip" => return Some(AclProto::Ip),
            "icmp" => 1,
            "tcp" => 6,
            "udp" => 17,
            _ => match OTHER_PROTOCOLS.iter().find(|(name, _)| *name == l) {
                Some((_, n)) => *n,
                None => l.parse::<u8>().ok()?,
            },
        };
        Some(match n {
            1 => AclProto::Icmp,
            6 => AclProto::Tcp,
            17 => AclProto::Udp,
            n => AclProto::Other(n),
        })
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

/// Nomi delle porte TCP e UDP accettati da IOS (come in Packet Tracer).
/// Alcuni numeri hanno un nome diverso in TCP e UDP (512 exec/biff, 513 login/who, 514 cmd/syslog):
/// nella visualizzazione si usa il primo dell'elenco.
pub const PORT_NAMES: [(&str, u16); 52] = [
    ("echo", 7),
    ("discard", 9),
    ("daytime", 13),
    ("chargen", 19),
    ("ftp-data", 20),
    ("ftp", 21),
    ("ssh", 22),
    ("telnet", 23),
    ("smtp", 25),
    ("time", 37),
    ("nameserver", 42),
    ("whois", 43),
    ("tacacs", 49),
    ("domain", 53),
    ("bootps", 67),
    ("bootpc", 68),
    ("tftp", 69),
    ("gopher", 70),
    ("finger", 79),
    ("www", 80),
    ("http", 80),
    ("hostname", 101),
    ("pop2", 109),
    ("pop3", 110),
    ("sunrpc", 111),
    ("ident", 113),
    ("nntp", 119),
    ("ntp", 123),
    ("netbios-ns", 137),
    ("netbios-dgm", 138),
    ("netbios-ss", 139),
    ("snmp", 161),
    ("snmptrap", 162),
    ("xdmcp", 177),
    ("bgp", 179),
    ("irc", 194),
    ("dnsix", 195),
    ("mobile-ip", 434),
    ("https", 443),
    ("isakmp", 500),
    ("exec", 512),
    ("biff", 512),
    ("login", 513),
    ("who", 513),
    ("cmd", 514),
    ("syslog", 514),
    ("lpd", 515),
    ("talk", 517),
    ("rip", 520),
    ("uucp", 540),
    ("klogin", 543),
    ("kshell", 544),
];

fn port_name(p: u16) -> String {
    PORT_NAMES.iter().find(|(_, n)| *n == p).map(|(s, _)| s.to_string()).unwrap_or_else(|| p.to_string())
}

fn parse_port(s: &str) -> Result<u16, String> {
    let l = s.to_ascii_lowercase();
    if let Some((_, n)) = PORT_NAMES.iter().find(|(name, _)| *name == l) {
        return Ok(*n);
    }
    s.parse().map_err(|_| invalid_at(s, "Porta non valida: scrivi un numero (0-65535) o un nome come www, ftp, telnet, domain."))
}

/// Tipi ICMP con nome accettati dopo la destinazione di una regola `icmp`.
pub const ICMP_TYPES: [(&str, u8); 16] = [
    ("echo-reply", 0),
    ("unreachable", 3),
    ("source-quench", 4),
    ("redirect", 5),
    ("echo", 8),
    ("router-advertisement", 9),
    ("router-solicitation", 10),
    ("time-exceeded", 11),
    ("parameter-problem", 12),
    ("timestamp-request", 13),
    ("timestamp-reply", 14),
    ("information-request", 15),
    ("information-reply", 16),
    ("mask-request", 17),
    ("mask-reply", 18),
    ("traceroute", 30),
];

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
            // Nel simulatore non c'è ancora traffico TCP, né GRE, OSPF, ecc.
            AclProto::Tcp | AclProto::Other(_) => false,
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
/// `what` è "origine" o "destinazione" (per i messaggi); gli avvisi finiscono in `warn`.
fn parse_addr(t: &[&str], i: &mut usize, standard: bool, what: &str, warn: &mut Vec<String>) -> Result<AddrMatch, String> {
    let Some(tok) = t.get(*i).copied() else {
        return Err(format!("{INCOMPLETE}\n% Manca l'indirizzo di {what}: any, host A.B.C.D oppure A.B.C.D seguito dalla wildcard"));
    };
    *i += 1;
    if tok.eq_ignore_ascii_case("any") {
        return Ok(AddrMatch::ANY);
    }
    if tok.eq_ignore_ascii_case("host") {
        let a = t.get(*i).copied().ok_or_else(|| format!("{INCOMPLETE}\n% Dopo host scrivi l'indirizzo IP (es. host 192.168.1.10)"))?;
        *i += 1;
        return Ok(AddrMatch::host(a.parse().map_err(|_| invalid_at(a, "Dopo host va un indirizzo IP (es. host 192.168.1.10)."))?));
    }
    let addr: Ipv4Addr = tok.parse().map_err(|_| {
        invalid_at(tok, &format!("Qui va l'indirizzo di {what}: any, host A.B.C.D oppure A.B.C.D con la wildcard (es. 192.168.1.0 0.0.0.255)."))
    })?;
    // Nelle ACL standard la wildcard è facoltativa (predefinita 0.0.0.0).
    let wtok = t.get(*i).copied();
    match wtok.and_then(|w| w.parse::<Ipv4Addr>().ok()) {
        Some(w) => {
            *i += 1;
            let wild = u32::from(w);
            if wild != 0 && wild != u32::MAX && wild.leading_ones() + wild.trailing_zeros() == 32 {
                warn.push(format!(
                    "% Attenzione: {w} è una subnet mask, ma nelle ACL va la wildcard mask (la maschera \"rovesciata\"): {}.\n  La regola è stata salvata come l'hai scritta: con {w} confronta solo i bit a 0 della wildcard.",
                    Ipv4Addr::from(!wild)
                ));
            } else if wild == u32::MAX && !addr.is_unspecified() {
                warn.push(format!("% Attenzione: la wildcard {w} accetta qualsiasi indirizzo (è come any). Per un solo host usa: host {addr}"));
            }
            Ok(AddrMatch { addr: Ipv4Addr::from(u32::from(addr) & !wild), wildcard: wild })
        }
        None if standard => Ok(AddrMatch::host(addr)),
        None => match wtok {
            Some(w) => Err(invalid_at(
                w,
                &format!("Dopo {addr} va la wildcard mask (es. {addr} 0.0.0.255 per una rete /24). Per un solo indirizzo scrivi: host {addr}"),
            )),
            None => Err(format!("{INCOMPLETE}\n% Dopo {addr} va la wildcard mask (es. 0.0.0.255), oppure scrivi host {addr}")),
        },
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
    let a = parse_port(t.get(*i + 1).ok_or(INCOMPLETE)?)?;
    *i += 2;
    let b = if op == PortOp::Range {
        let b = parse_port(t.get(*i).ok_or(INCOMPLETE)?)?;
        *i += 1;
        b
    } else {
        a
    };
    Ok(Some(PortMatch { op, a, b }))
}

/// Interpreta una regola a partire da `permit|deny|remark ...`.
pub fn parse_rule(extended: bool, t: &[&str]) -> Result<AclRule, String> {
    parse_rule_warn(extended, t).map(|(r, _)| r)
}

/// Come [`parse_rule`], ma restituisce anche gli avvisi (es. subnet mask usata come wildcard).
pub fn parse_rule_warn(extended: bool, t: &[&str]) -> Result<(AclRule, Vec<String>), String> {
    let mut warn = Vec::new();
    let first = *t.first().ok_or(INCOMPLETE)?;
    let action = first.to_ascii_lowercase();
    if "remark".starts_with(&action) && action.len() >= 3 {
        let rule = AclRule {
            permit: true,
            proto: AclProto::Ip,
            src: AddrMatch::ANY,
            dst: AddrMatch::ANY,
            src_port: None,
            dst_port: None,
            icmp_type: None,
            remark: Some(t[1..].join(" ")),
            seq: 0,
        };
        return Ok((rule, warn));
    }
    let permit = match action.as_str() {
        a if "permit".starts_with(a) && a.len() >= 2 => true,
        a if "deny".starts_with(a) && !a.is_empty() => false,
        _ => return Err(invalid_at(first, "Qui va permit, deny oppure remark.")),
    };
    let mut i = 1;
    if !extended {
        let src = parse_addr(t, &mut i, true, "origine", &mut warn)?;
        if let Some(x) = t.get(i).copied()
            && !x.eq_ignore_ascii_case("log")
        {
            let hint = if x.parse::<Ipv4Addr>().is_ok() || x.eq_ignore_ascii_case("any") || x.eq_ignore_ascii_case("host") {
                "Un'ACL standard controlla solo l'origine. Per indicare anche la destinazione usa un'ACL estesa (100-199): access-list 110 deny ip ORIGINE DESTINAZIONE"
            } else {
                "Dopo l'indirizzo di origine di un'ACL standard può esserci solo log."
            };
            return Err(invalid_at(x, hint));
        }
        let rule = AclRule { permit, proto: AclProto::Ip, src, dst: AddrMatch::ANY, src_port: None, dst_port: None, icmp_type: None, remark: None, seq: 0 };
        return Ok((rule, warn));
    }
    let ptok = t.get(i).copied().ok_or_else(|| format!("{INCOMPLETE}\n% Dopo {action} va il protocollo: ip, icmp, tcp o udp"))?;
    let proto = AclProto::parse(ptok).ok_or_else(|| {
        let hint = if ptok.parse::<Ipv4Addr>().is_ok() || ptok.eq_ignore_ascii_case("any") || ptok.eq_ignore_ascii_case("host") {
            format!(
                "Nelle ACL estese dopo {action} va prima il protocollo (ip, icmp, tcp, udp), poi origine e destinazione.\n  Esempio: {action} ip 192.168.1.0 0.0.0.255 host 192.168.2.2"
            )
        } else {
            "Protocollo non valido: usa ip, icmp, tcp, udp (oppure gre, ospf, eigrp, esp, ahp o un numero 0-255).".to_string()
        };
        invalid_at(ptok, &hint)
    })?;
    i += 1;
    let src = parse_addr(t, &mut i, false, "origine", &mut warn)?;
    let ports = matches!(proto, AclProto::Tcp | AclProto::Udp);
    let src_port = if ports { parse_port_match(t, &mut i)? } else { None };
    let dst = parse_addr(t, &mut i, false, "destinazione", &mut warn)?;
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
    while let Some(x) = t.get(i).copied() {
        let l = x.to_ascii_lowercase();
        let ok = l == "log" || l == "log-input" || (l == "established" && proto == AclProto::Tcp);
        if !ok {
            let hint = match proto {
                AclProto::Icmp => "Dopo la destinazione di una regola icmp può esserci il tipo (echo, echo-reply, unreachable, time-exceeded, …) e log.",
                AclProto::Tcp | AclProto::Udp => "Dopo la destinazione può esserci la porta (eq www, gt 1023, range 20 21, …) e log.",
                _ => "Dopo la destinazione può esserci solo log. Per filtrare le porte usa tcp o udp al posto di ip.",
            };
            return Err(invalid_at(x, hint));
        }
        i += 1;
    }
    Ok((AclRule { permit, proto, src, dst, src_port, dst_port, icmp_type, remark: None, seq: 0 }, warn))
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
