//! Indirizzi di livello 2 (MAC) e livello 3 (IPv4 con prefisso).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

/// Indirizzo MAC a 48 bit.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Debug)]
pub struct Mac(pub [u8; 6]);

impl Mac {
    pub const BROADCAST: Mac = Mac([0xff; 6]);
    pub const ZERO: Mac = Mac([0; 6]);

    pub fn is_broadcast(&self) -> bool {
        *self == Self::BROADCAST
    }

    /// Bit "group" acceso: broadcast o multicast.
    pub fn is_group(&self) -> bool {
        self.0[0] & 1 == 1
    }

    /// MAC multicast IPv4 (01:00:5e + 23 bit bassi dell'indirizzo).
    pub fn ipv4_multicast(ip: Ipv4Addr) -> Mac {
        let o = ip.octets();
        Mac([0x01, 0x00, 0x5e, o[1] & 0x7f, o[2], o[3]])
    }

    /// MAC multicast IPv6 (33:33 + ultimi 32 bit dell'indirizzo).
    pub fn ipv6_multicast(ip: Ipv6Addr) -> Mac {
        let o = ip.octets();
        Mac([0x33, 0x33, o[12], o[13], o[14], o[15]])
    }

    /// Identificatore d'interfaccia EUI-64 (RFC 4291): FFFE al centro, bit U/L invertito.
    pub fn eui64(&self) -> [u8; 8] {
        let m = self.0;
        [m[0] ^ 0x02, m[1], m[2], 0xff, 0xfe, m[3], m[4], m[5]]
    }

    /// Indirizzo link-local fe80::/64 derivato dal MAC.
    pub fn link_local(&self) -> Ipv6Addr {
        let mut o = [0u8; 16];
        o[0] = 0xfe;
        o[1] = 0x80;
        o[8..].copy_from_slice(&self.eui64());
        Ipv6Addr::from(o)
    }

    /// Genera un MAC "amministrato localmente" a partire da un contatore.
    pub fn from_counter(n: u32) -> Mac {
        let b = n.to_be_bytes();
        Mac([0x02, 0x4e, b[0], b[1], b[2], b[3]])
    }
}

impl fmt::Display for Mac {
    /// Formato a gruppi di 4 cifre esadecimali: `024e.0000.0001`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.0;
        write!(
            f,
            "{:02x}{:02x}.{:02x}{:02x}.{:02x}{:02x}",
            m[0], m[1], m[2], m[3], m[4], m[5]
        )
    }
}

/// Indirizzo IPv4 con lunghezza del prefisso (es. 192.168.1.10/24).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct Ipv4Cidr {
    pub addr: Ipv4Addr,
    pub prefix: u8,
}

impl Ipv4Cidr {
    pub fn new(addr: Ipv4Addr, prefix: u8) -> Self {
        Self { addr, prefix: prefix.min(32) }
    }

    pub fn mask_u32(&self) -> u32 {
        prefix_to_mask(self.prefix)
    }

    pub fn mask(&self) -> Ipv4Addr {
        Ipv4Addr::from(self.mask_u32())
    }

    pub fn network(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.addr) & self.mask_u32())
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.addr) | !self.mask_u32())
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        (u32::from(ip) & self.mask_u32()) == (u32::from(self.addr) & self.mask_u32())
    }

    /// Restituisce la stessa rete con l'indirizzo normalizzato (bit host a zero).
    pub fn as_network(&self) -> Ipv4Cidr {
        Ipv4Cidr::new(self.network(), self.prefix)
    }
}

impl fmt::Display for Ipv4Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

impl FromStr for Ipv4Cidr {
    type Err = String;
    /// Accetta `a.b.c.d/nn`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (ip, pfx) = s
            .trim()
            .split_once('/')
            .ok_or_else(|| format!("formato non valido: '{s}' (atteso a.b.c.d/nn)"))?;
        let addr: Ipv4Addr = ip.trim().parse().map_err(|_| format!("IP non valido: '{ip}'"))?;
        let prefix: u8 = pfx.trim().parse().map_err(|_| format!("prefisso non valido: '{pfx}'"))?;
        if prefix > 32 {
            return Err(format!("prefisso fuori intervallo: {prefix}"));
        }
        Ok(Ipv4Cidr::new(addr, prefix))
    }
}

/// Indirizzo IPv6 con lunghezza del prefisso (es. 2001:db8:1::1/64).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct Ipv6Cidr {
    pub addr: Ipv6Addr,
    pub prefix: u8,
}

impl Ipv6Cidr {
    pub fn new(addr: Ipv6Addr, prefix: u8) -> Self {
        Self { addr, prefix: prefix.min(128) }
    }

    fn mask(&self) -> u128 {
        if self.prefix == 0 { 0 } else { u128::MAX << (128 - self.prefix.min(128) as u32) }
    }

    pub fn network(&self) -> Ipv6Addr {
        Ipv6Addr::from(u128::from(self.addr) & self.mask())
    }

    pub fn contains(&self, ip: Ipv6Addr) -> bool {
        (u128::from(ip) & self.mask()) == (u128::from(self.addr) & self.mask())
    }

    pub fn as_network(&self) -> Ipv6Cidr {
        Ipv6Cidr::new(self.network(), self.prefix)
    }

    /// Indirizzo ottenuto unendo il prefisso /64 con l'identificatore EUI-64 del MAC.
    pub fn with_eui64(&self, mac: Mac) -> Ipv6Cidr {
        let mut o = self.network().octets();
        o[8..].copy_from_slice(&mac.eui64());
        Ipv6Cidr::new(Ipv6Addr::from(o), self.prefix)
    }
}

impl fmt::Display for Ipv6Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

impl FromStr for Ipv6Cidr {
    type Err = String;
    /// Accetta `x:x::x/nn`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (ip, pfx) = s.trim().split_once('/').ok_or_else(|| format!("formato non valido: '{s}' (atteso 2001:db8::1/64)"))?;
        let addr: Ipv6Addr = ip.trim().parse().map_err(|_| format!("IPv6 non valido: '{ip}'"))?;
        let prefix: u8 = pfx.trim().parse().map_err(|_| format!("prefisso non valido: '{pfx}'"))?;
        if prefix > 128 {
            return Err(format!("prefisso fuori intervallo: {prefix}"));
        }
        Ok(Ipv6Cidr::new(addr, prefix))
    }
}

/// L'indirizzo è link-local (fe80::/10)?
pub fn is_link_local6(ip: Ipv6Addr) -> bool {
    ip.segments()[0] & 0xffc0 == 0xfe80
}

/// Indirizzo multicast "solicited-node" (ff02::1:ffXX:XXXX) usato dal Neighbor Discovery.
pub fn solicited_node(ip: Ipv6Addr) -> Ipv6Addr {
    let o = ip.octets();
    Ipv6Addr::new(0xff02, 0, 0, 0, 0, 1, 0xff00 | o[13] as u16, u16::from_be_bytes([o[14], o[15]]))
}

pub const ALL_NODES6: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
pub const ALL_ROUTERS6: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 2);
pub const RIP_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 9);

/// Rete "classful" di un indirizzo (usata da RIP: network e auto-summary).
pub fn classful_network(ip: Ipv4Addr) -> Ipv4Cidr {
    Ipv4Cidr::new(ip, default_prefix_for(ip)).as_network()
}

/// Converte una wildcard mask (0.0.0.255) nel numero; accetta solo wildcard valide.
pub fn parse_wildcard(s: &str) -> Result<u32, String> {
    let w: Ipv4Addr = s.parse().map_err(|_| format!("wildcard non valida: {s}"))?;
    Ok(u32::from(w))
}

pub fn prefix_to_mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix.min(32) as u32)
    }
}

/// Converte una subnet mask puntata (255.255.255.0) in lunghezza del prefisso.
/// Restituisce errore se la maschera non è contigua.
pub fn mask_to_prefix(mask: Ipv4Addr) -> Result<u8, String> {
    let m = u32::from(mask);
    let ones = m.leading_ones();
    if m.checked_shl(ones).unwrap_or(0) != 0 {
        return Err(format!("subnet mask non contigua: {mask}"));
    }
    Ok(ones as u8)
}

/// Prefisso "classful" suggerito per un indirizzo (classe A/B/C).
pub fn default_prefix_for(ip: Ipv4Addr) -> u8 {
    match ip.octets()[0] {
        0..=127 => 8,
        128..=191 => 16,
        _ => 24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_roundtrip() {
        for p in 0..=32u8 {
            let m = Ipv4Addr::from(prefix_to_mask(p));
            assert_eq!(mask_to_prefix(m).unwrap(), p);
        }
        assert!(mask_to_prefix("255.0.255.0".parse().unwrap()).is_err());
    }

    #[test]
    fn ipv6_helpers() {
        let mac = Mac([0x02, 0x4e, 0, 0, 0, 1]);
        assert_eq!(mac.link_local(), "fe80::4e:ff:fe00:1".parse::<Ipv6Addr>().unwrap());
        let c: Ipv6Cidr = "2001:db8:1::/64".parse().unwrap();
        assert_eq!(c.with_eui64(mac).addr, "2001:db8:1:0:4e:ff:fe00:1".parse::<Ipv6Addr>().unwrap());
        assert!(c.contains("2001:db8:1::99".parse().unwrap()));
        assert!(!c.contains("2001:db8:2::1".parse().unwrap()));
        assert_eq!(solicited_node("2001:db8::1:2345:6789".parse().unwrap()), "ff02::1:ff45:6789".parse::<Ipv6Addr>().unwrap());
        assert!(is_link_local6(mac.link_local()));
    }

    #[test]
    fn cidr_contains() {
        let c: Ipv4Cidr = "192.168.1.10/24".parse().unwrap();
        assert!(c.contains("192.168.1.200".parse().unwrap()));
        assert!(!c.contains("192.168.2.1".parse().unwrap()));
        assert_eq!(c.network(), "192.168.1.0".parse::<Ipv4Addr>().unwrap());
        assert_eq!(c.broadcast(), "192.168.1.255".parse::<Ipv4Addr>().unwrap());
    }
}
