//! Dispositivi di rete, interfacce e configurazione.

use crate::acl::Acl;
use crate::addr::{classful_network, Ipv4Cidr, Ipv6Cidr, Mac};
use crate::nat::{NatConfig, NatEntry, NatSide};
use crate::packet::{Ipv4Packet, Ipv6Packet};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, Ipv6Addr};

pub type DeviceId = u32;
pub type LinkId = u32;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum DeviceKind {
    Pc,
    Laptop,
    Server,
    Hub,
    Switch,
    Router,
    AccessPoint,
    Smartphone,
}

impl DeviceKind {
    pub const ALL: [DeviceKind; 8] = [
        DeviceKind::Router,
        DeviceKind::Switch,
        DeviceKind::Hub,
        DeviceKind::AccessPoint,
        DeviceKind::Pc,
        DeviceKind::Laptop,
        DeviceKind::Server,
        DeviceKind::Smartphone,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            DeviceKind::Pc => "PC",
            DeviceKind::Laptop => "Laptop",
            DeviceKind::Server => "Server",
            DeviceKind::Hub => "Hub",
            DeviceKind::Switch => "Switch",
            DeviceKind::Router => "Router",
            DeviceKind::AccessPoint => "Access Point",
            DeviceKind::Smartphone => "Smartphone",
        }
    }

    /// Modello mostrato nell'interfaccia.
    pub fn model(&self) -> &'static str {
        match self {
            DeviceKind::Pc => "NPT-PC",
            DeviceKind::Laptop => "NPT-Laptop",
            DeviceKind::Server => "NPT-Server",
            DeviceKind::Hub => "NPT-Hub8",
            DeviceKind::Switch => "NPT-SW24",
            DeviceKind::Router => "NPT-R3G2S",
            DeviceKind::AccessPoint => "NPT-AP",
            DeviceKind::Smartphone => "NPT-Phone",
        }
    }

    pub fn name_prefix(&self) -> &'static str {
        match self {
            DeviceKind::AccessPoint => "AccessPoint",
            k => k.label(),
        }
    }

    /// Ha una scheda di rete wireless (si associa a un access point).
    pub fn is_wifi_client(&self) -> bool {
        matches!(self, DeviceKind::Laptop | DeviceKind::Smartphone)
    }

    /// Il dispositivo è un terminale (ha un default gateway, non inoltra IP).
    pub fn is_host(&self) -> bool {
        matches!(self, DeviceKind::Pc | DeviceKind::Laptop | DeviceKind::Server | DeviceKind::Smartphone)
    }

    /// Il dispositivo inoltra frame a livello 1/2.
    pub fn is_l2(&self) -> bool {
        matches!(self, DeviceKind::Hub | DeviceKind::Switch | DeviceKind::AccessPoint)
    }

    pub fn is_router(&self) -> bool {
        matches!(self, DeviceKind::Router)
    }

    /// Ha una riga di comando in stile IOS.
    pub fn has_cli(&self) -> bool {
        matches!(self, DeviceKind::Router | DeviceKind::Switch)
    }

    /// Può avere un indirizzo IP (anche solo di gestione).
    pub fn has_ip(&self) -> bool {
        !matches!(self, DeviceKind::Hub | DeviceKind::AccessPoint)
    }

    pub fn default_ports(&self) -> Vec<String> {
        match self {
            DeviceKind::Pc | DeviceKind::Server => vec!["FastEthernet0".into()],
            DeviceKind::Laptop | DeviceKind::AccessPoint => vec!["FastEthernet0".into(), "Wireless0".into()],
            DeviceKind::Smartphone => vec!["Wireless0".into()],
            DeviceKind::Hub => (0..8).map(|i| format!("Port{i}")).collect(),
            DeviceKind::Switch => {
                let mut v: Vec<String> = (1..=24).map(|i| format!("FastEthernet0/{i}")).collect();
                v.push("GigabitEthernet0/1".into());
                v.push("GigabitEthernet0/2".into());
                v
            }
            DeviceKind::Router => {
                let mut v: Vec<String> = (0..3).map(|i| format!("GigabitEthernet0/{i}")).collect();
                // Porte seriali WAN per le dorsali tra router.
                v.push("Serial0/0/0".into());
                v.push("Serial0/0/1".into());
                v
            }
        }
    }
}

/// Abbrevia un nome di interfaccia: `FastEthernet0/1` → `Fa0/1`.
pub fn short_iface_name(name: &str) -> String {
    for (long, short) in [
        ("GigabitEthernet", "Gi"),
        ("FastEthernet", "Fa"),
        ("Ethernet", "Eth"),
        ("Serial", "Se"),
        ("Wireless", "Wl"),
        ("Port", "P"),
    ] {
        if let Some(rest) = name.strip_prefix(long) {
            return format!("{short}{rest}");
        }
    }
    name.to_string()
}

/// Espande un nome abbreviato (`g0/0`, `fa0/1`, `gig 0/0.10`, `vlan 1`)
/// nel nome completo (`GigabitEthernet0/0`, ...). Non verifica che esista.
pub fn expand_iface_name(input: &str) -> Option<String> {
    let s: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (ty, rest) = s.split_at(split);
    let ty = ty.to_ascii_lowercase();
    if ty.is_empty() {
        return None;
    }
    let full = ["GigabitEthernet", "FastEthernet", "Ethernet", "Serial", "Vlan", "Wireless", "Port"]
        .into_iter()
        .find(|t| t.to_ascii_lowercase().starts_with(&ty))?;
    Some(format!("{full}{rest}"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum PortMode {
    #[default]
    Access,
    Trunk,
}

/// Configurazione di livello 2 di una porta di switch.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct SwitchPort {
    pub mode: PortMode,
    pub access_vlan: u16,
    pub native_vlan: u16,
    /// VLAN permesse sul trunk; `None` = tutte.
    pub allowed: Option<Vec<u16>>,
}

impl Default for SwitchPort {
    fn default() -> Self {
        Self { mode: PortMode::Access, access_vlan: 1, native_vlan: 1, allowed: None }
    }
}

impl SwitchPort {
    pub fn carries(&self, vlan: u16) -> bool {
        match self.mode {
            PortMode::Access => self.access_vlan == vlan,
            PortMode::Trunk => self.allowed.as_ref().is_none_or(|a| a.contains(&vlan)),
        }
    }

    /// VLAN di appartenenza di un frame in ingresso, `None` = da scartare.
    pub fn ingress_vlan(&self, tag: Option<u16>) -> Option<u16> {
        let v = match (self.mode, tag) {
            (PortMode::Access, None) => self.access_vlan,
            (PortMode::Access, Some(_)) => return None,
            (PortMode::Trunk, None) => self.native_vlan,
            (PortMode::Trunk, Some(t)) => t,
        };
        self.carries(v).then_some(v)
    }

    /// Tag da applicare in uscita: `None` = la porta non trasporta la VLAN,
    /// `Some(None)` = senza tag, `Some(Some(v))` = con tag 802.1Q.
    pub fn egress_tag(&self, vlan: u16) -> Option<Option<u16>> {
        if !self.carries(vlan) {
            return None;
        }
        match self.mode {
            PortMode::Access => Some(None),
            PortMode::Trunk if vlan == self.native_vlan => Some(None),
            PortMode::Trunk => Some(Some(vlan)),
        }
    }
}

/// Formatta un elenco di VLAN compattando gli intervalli: `1-5,10,20-22`.
pub fn format_vlan_list(v: &[u16]) -> String {
    let mut v = v.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let start = v[i];
        let mut end = start;
        while i + 1 < v.len() && v[i + 1] == end + 1 {
            i += 1;
            end = v[i];
        }
        out.push(if start == end { start.to_string() } else { format!("{start}-{end}") });
        i += 1;
    }
    out.join(",")
}

/// Interpreta `1-5,10,20-22` in un elenco di VLAN.
pub fn parse_vlan_list(s: &str) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let a: u16 = a.trim().parse().map_err(|_| format!("VLAN non valida: {part}"))?;
        let b: u16 = b.trim().parse().map_err(|_| format!("VLAN non valida: {part}"))?;
        if a == 0 || b > 4094 || a > b {
            return Err(format!("intervallo VLAN non valido: {part}"));
        }
        out.extend(a..=b);
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum IfaceKind {
    #[default]
    Physical,
    /// Sottointerfaccia di router con incapsulamento 802.1Q.
    Sub { parent: usize, vlan: u16 },
    /// Interfaccia virtuale di switch (SVI), es. `Vlan1`.
    Svi { vlan: u16 },
    /// Scheda o radio Wi-Fi: nessun cavo, si associa a un access point.
    Wireless,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Interface {
    pub name: String,
    pub mac: Mac,
    pub ip: Option<Ipv4Cidr>,
    /// Stato amministrativo (equivalente a `shutdown` / `no shutdown`).
    pub enabled: bool,
    #[serde(default)]
    pub link: Option<LinkId>,
    #[serde(default)]
    pub kind: IfaceKind,
    #[serde(default)]
    pub switchport: SwitchPort,
    #[serde(default)]
    pub description: String,
    /// L'indirizzo viene ottenuto via DHCP.
    #[serde(default)]
    pub dhcp_client: bool,
    /// `ip helper-address`: inoltra le richieste DHCP a questo server.
    #[serde(default)]
    pub helper: Option<Ipv4Addr>,
    /// Indirizzi IPv6 globali (statici o ottenuti con SLAAC).
    #[serde(default)]
    pub ipv6: Vec<Ipv6Cidr>,
    /// `ipv6 enable`: solo indirizzo link-local.
    #[serde(default)]
    pub ipv6_enabled: bool,
    /// `ipv6 address autoconfig` / configurazione automatica (SLAAC).
    #[serde(default)]
    pub ipv6_autoconfig: bool,
    /// Link-local impostato a mano (`ipv6 address fe80::1 link-local`).
    #[serde(default)]
    pub ipv6_ll: Option<Ipv6Addr>,
    /// `ip access-group NOME in`
    #[serde(default)]
    pub acl_in: Option<String>,
    /// `ip access-group NOME out`
    #[serde(default)]
    pub acl_out: Option<String>,
    /// `ip nat inside` / `ip nat outside`
    #[serde(default)]
    pub nat: NatSide,
    /// Sottointerfaccia della VLAN nativa (`encapsulation dot1Q N native`): frame senza tag.
    #[serde(default)]
    pub native: bool,
}

impl Interface {
    pub fn new(name: String, mac: Mac, kind: IfaceKind, enabled: bool) -> Self {
        Self {
            name,
            mac,
            ip: None,
            enabled,
            link: None,
            kind,
            switchport: SwitchPort::default(),
            description: String::new(),
            dhcp_client: false,
            helper: None,
            ipv6: Vec::new(),
            ipv6_enabled: false,
            ipv6_autoconfig: false,
            ipv6_ll: None,
            acl_in: None,
            acl_out: None,
            nat: NatSide::None,
            native: false,
        }
    }

    /// Porta che può ricevere un cavo.
    pub fn is_cable_port(&self) -> bool {
        self.kind == IfaceKind::Physical
    }

    pub fn is_wireless(&self) -> bool {
        self.kind == IfaceKind::Wireless
    }

    /// Porta "di rete" di un terminale (cablata o wireless).
    pub fn is_nic(&self) -> bool {
        matches!(self.kind, IfaceKind::Physical | IfaceKind::Wireless)
    }

    /// Indirizzo link-local IPv6 dell'interfaccia.
    pub fn link_local6(&self) -> Ipv6Addr {
        self.ipv6_ll.unwrap_or_else(|| self.mac.link_local())
    }
    pub fn is_physical(&self) -> bool {
        self.kind == IfaceKind::Physical
    }

    /// Porta seriale WAN (collegamento punto-punto, senza ARP).
    pub fn is_serial(&self) -> bool {
        self.name.starts_with("Serial")
    }

    /// Porta Gigabit (accetta anche la fibra ottica).
    pub fn is_gigabit(&self) -> bool {
        self.name.starts_with("GigabitEthernet")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StaticRoute {
    pub network: Ipv4Cidr,
    pub next_hop: Ipv4Addr,
}

/// Rotta statica IPv6: `ipv6 route PREFISSO [interfaccia] [next-hop]`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StaticRoute6 {
    pub network: Ipv6Cidr,
    pub next_hop: Option<Ipv6Addr>,
    pub iface: Option<String>,
}

/// Configurazione `router rip`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RipConfig {
    /// `None`: predefinita (invia v1, accetta v1 e v2).
    pub version: Option<u8>,
    /// Reti classful annunciate (`network 10.0.0.0`).
    pub networks: Vec<Ipv4Addr>,
    pub passive: Vec<String>,
    pub auto_summary: bool,
    #[serde(default)]
    pub redistribute_static: bool,
    #[serde(default)]
    pub default_originate: bool,
    /// `redistribute connected`: annuncia anche le reti connesse fuori dai `network`.
    #[serde(default)]
    pub redistribute_connected: bool,
}

impl Default for RipConfig {
    fn default() -> Self {
        Self { version: None, networks: Vec::new(), passive: Vec::new(), auto_summary: true, redistribute_static: false, default_originate: false, redistribute_connected: false }
    }
}

impl RipConfig {
    pub fn send_version(&self) -> u8 {
        self.version.unwrap_or(1)
    }

    pub fn accepts(&self, v: u8) -> bool {
        self.version.is_none_or(|x| x == v)
    }

    /// L'indirizzo dell'interfaccia rientra in uno dei `network`?
    pub fn covers(&self, ip: Ipv4Addr) -> bool {
        self.networks.iter().any(|n| classful_network(*n).contains(ip))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum WifiSecurity {
    #[default]
    Open,
    Wpa2Psk,
}

impl WifiSecurity {
    pub fn label(&self) -> &'static str {
        match self {
            WifiSecurity::Open => "Aperta",
            WifiSecurity::Wpa2Psk => "WPA2-PSK",
        }
    }
}

/// Parametri Wi-Fi: per un access point la rete offerta, per un client quella a cui collegarsi.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct WifiConfig {
    pub ssid: String,
    pub security: WifiSecurity,
    pub key: String,
    pub channel: u8,
}

impl Default for WifiConfig {
    fn default() -> Self {
        Self { ssid: "Default".into(), security: WifiSecurity::Open, key: String::new(), channel: 6 }
    }
}

impl WifiConfig {
    /// Il client con questa configurazione può associarsi all'AP `ap`?
    pub fn matches(&self, ap: &WifiConfig) -> bool {
        self.ssid == ap.ssid && self.security == ap.security && (ap.security == WifiSecurity::Open || self.key == ap.key)
    }
}

/// Portata del segnale Wi-Fi sull'area di lavoro (in unità della griglia).
pub const WIFI_RANGE: f32 = 320.0;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DhcpPool {
    pub name: String,
    pub network: Option<Ipv4Cidr>,
    pub default_router: Option<Ipv4Addr>,
    pub dns: Option<Ipv4Addr>,
    /// Primo indirizzo assegnabile (se assente: primo host della rete).
    #[serde(default)]
    pub start: Option<Ipv4Addr>,
    /// Numero massimo di indirizzi (se assente: tutta la rete).
    #[serde(default)]
    pub max_users: Option<u32>,
}

impl DhcpPool {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), network: None, default_router: None, dns: None, start: None, max_users: None }
    }

    /// Indirizzi candidati in ordine.
    pub fn candidates(&self) -> Vec<Ipv4Addr> {
        let Some(net) = self.network else { return vec![] };
        if net.prefix >= 31 {
            return vec![];
        }
        let first = u32::from(net.network()).saturating_add(1);
        let last = u32::from(net.broadcast()).saturating_sub(1);
        let start = self.start.map(u32::from).unwrap_or(first).max(first);
        let max = self.max_users.unwrap_or(u32::MAX) as u64;
        (start..=last).take(max.min(65536) as usize).map(Ipv4Addr::from).collect()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Services {
    pub dhcp: bool,
    pub dns: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DhcpLease {
    pub mac: Mac,
    pub ip: Ipv4Addr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RouteKind {
    Connected,
    Local,
    Static,
    Default,
    Rip,
}

impl RouteKind {
    /// Distanza amministrativa.
    pub fn distance(&self) -> u8 {
        match self {
            RouteKind::Connected | RouteKind::Local => 0,
            RouteKind::Static | RouteKind::Default => 1,
            RouteKind::Rip => 120,
        }
    }
}

/// Rotta imparata con RIP.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RipRoute {
    pub network: Ipv4Cidr,
    pub next_hop: Ipv4Addr,
    pub iface: usize,
    pub metric: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct RouteEntry6 {
    pub kind: RouteKind,
    pub network: Ipv6Cidr,
    pub next_hop: Option<Ipv6Addr>,
    pub iface: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct RouteEntry {
    pub kind: RouteKind,
    pub network: Ipv4Cidr,
    /// `None` per le reti direttamente connesse.
    pub next_hop: Option<Ipv4Addr>,
    pub iface: usize,
    /// Metrica (hop count per RIP, 0 altrimenti).
    pub metric: u8,
}

/// Pacchetto in attesa che l'ARP risolva il next hop.
#[derive(Clone, Debug)]
pub struct PendingPacket {
    pub iface: usize,
    pub next_hop: Ipv4Addr,
    pub packet: Ipv4Packet,
    pub pdu_id: u64,
    pub since_tick: u64,
}

/// Pacchetto IPv6 in attesa del Neighbor Discovery.
#[derive(Clone, Debug)]
pub struct PendingPacket6 {
    pub iface: usize,
    pub next_hop: Ipv6Addr,
    pub packet: Ipv6Packet,
    pub pdu_id: u64,
    pub since_tick: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DhcpClientState {
    Idle,
    Discovering { xid: u32, iface: usize },
    Requesting { xid: u32, iface: usize },
    Bound,
    Failed,
}

/// Stato di esecuzione: non viene salvato su file.
#[derive(Clone, Debug)]
pub struct RuntimeState {
    pub arp_table: BTreeMap<Ipv4Addr, Mac>,
    /// Tabella MAC dello switch: (VLAN, MAC) → indice della porta.
    pub mac_table: BTreeMap<(u16, Mac), usize>,
    pub pending: Vec<PendingPacket>,
    pub dhcp: DhcpClientState,
    pub rip_routes: Vec<RipRoute>,
    /// Contatori delle regole ACL: (nome ACL, indice regola) → pacchetti.
    pub acl_hits: BTreeMap<(String, usize), u64>,
    pub nat_table: Vec<NatEntry>,
    /// Neighbor cache IPv6.
    pub nd_table: BTreeMap<Ipv6Addr, Mac>,
    pub pending6: Vec<PendingPacket6>,
    /// Access point a cui il client è associato.
    pub assoc: Option<DeviceId>,
    /// Access point: MAC dei client wireless → dispositivo.
    pub wifi_table: BTreeMap<Mac, DeviceId>,
    /// Server DHCP: indirizzi offerti e non ancora confermati (riservati).
    pub dhcp_offers: Vec<DhcpLease>,
    /// Interfaccia da cui si è sentito ogni vicino link-local IPv6 (fe80::/10 vale solo sul suo link).
    pub ll_iface: BTreeMap<Ipv6Addr, usize>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            arp_table: BTreeMap::new(),
            mac_table: BTreeMap::new(),
            pending: Vec::new(),
            dhcp: DhcpClientState::Idle,
            rip_routes: Vec::new(),
            acl_hits: BTreeMap::new(),
            nat_table: Vec::new(),
            nd_table: BTreeMap::new(),
            pending6: Vec::new(),
            assoc: None,
            wifi_table: BTreeMap::new(),
            dhcp_offers: Vec::new(),
            ll_iface: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub name: String,
    pub pos: [f32; 2],
    pub interfaces: Vec<Interface>,
    /// Default gateway (terminali) o `ip default-gateway` (switch).
    #[serde(default)]
    pub gateway: Option<Ipv4Addr>,
    #[serde(default)]
    pub dns_server: Option<Ipv4Addr>,
    /// Rotte statiche (solo per i router).
    #[serde(default)]
    pub static_routes: Vec<StaticRoute>,
    /// Database VLAN (solo switch).
    #[serde(default)]
    pub vlans: BTreeMap<u16, String>,
    #[serde(default)]
    pub enable_secret: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub dhcp_pools: Vec<DhcpPool>,
    #[serde(default)]
    pub dhcp_excluded: Vec<(Ipv4Addr, Ipv4Addr)>,
    #[serde(default)]
    pub dhcp_leases: Vec<DhcpLease>,
    #[serde(default)]
    pub services: Services,
    #[serde(default)]
    pub dns_records: Vec<(String, Ipv4Addr)>,
    #[serde(default)]
    pub rip: Option<RipConfig>,
    /// ACL numerate e con nome.
    #[serde(default)]
    pub acls: BTreeMap<String, Acl>,
    #[serde(default)]
    pub nat: NatConfig,
    /// `ipv6 unicast-routing`
    #[serde(default)]
    pub ipv6_routing: bool,
    #[serde(default)]
    pub ipv6_routes: Vec<StaticRoute6>,
    /// Default gateway IPv6 dei terminali.
    #[serde(default)]
    pub ipv6_gateway: Option<Ipv6Addr>,
    #[serde(default)]
    pub wifi: WifiConfig,
    #[serde(skip)]
    pub state: RuntimeState,
}

impl Device {
    pub fn new(id: DeviceId, kind: DeviceKind, name: String, pos: [f32; 2], macs: &mut impl FnMut() -> Mac) -> Self {
        let mut interfaces: Vec<Interface> = kind
            .default_ports()
            .into_iter()
            .map(|name| {
                let wl = name.starts_with("Wireless");
                // Come sui router reali, le interfacce dei router partono spente.
                let mut i = Interface::new(name, macs(), if wl { IfaceKind::Wireless } else { IfaceKind::Physical }, !kind.is_router());
                // Gli smartphone chiedono l'indirizzo al DHCP appena si collegano al Wi-Fi.
                i.dhcp_client = wl && kind == DeviceKind::Smartphone;
                i
            })
            .collect();
        let mut vlans = BTreeMap::new();
        if kind == DeviceKind::Switch {
            vlans.insert(1, "default".to_string());
            interfaces.push(Interface::new("Vlan1".into(), macs(), IfaceKind::Svi { vlan: 1 }, false));
        }
        Self {
            id,
            kind,
            name,
            pos,
            interfaces,
            gateway: None,
            dns_server: None,
            static_routes: Vec::new(),
            vlans,
            enable_secret: None,
            banner: None,
            dhcp_pools: Vec::new(),
            dhcp_excluded: Vec::new(),
            dhcp_leases: Vec::new(),
            services: Services::default(),
            dns_records: Vec::new(),
            rip: None,
            acls: BTreeMap::new(),
            nat: NatConfig::default(),
            ipv6_routing: false,
            ipv6_routes: Vec::new(),
            ipv6_gateway: None,
            wifi: WifiConfig::default(),
            state: RuntimeState::default(),
        }
    }

    /// Cerca un'interfaccia per nome completo o abbreviato.
    pub fn iface_by_name(&self, name: &str) -> Option<usize> {
        let full = expand_iface_name(name).unwrap_or_else(|| name.to_string()).to_ascii_lowercase();
        self.interfaces.iter().position(|i| i.name.to_ascii_lowercase() == full)
    }

    pub fn first_free_iface(&self) -> Option<usize> {
        self.interfaces.iter().position(|i| i.is_cable_port() && i.link.is_none())
    }

    /// Prima porta libera adatta a un collegamento verso un dispositivo di tipo `peer`:
    /// tra due router si preferiscono le porte seriali (dorsale WAN).
    pub fn free_iface_for(&self, peer: DeviceKind) -> Option<usize> {
        let free = |want_serial: bool| {
            self.interfaces.iter().position(|i| i.is_cable_port() && i.link.is_none() && i.is_serial() == want_serial)
        };
        if self.kind.is_router() && peer.is_router() {
            free(true).or_else(|| free(false))
        } else {
            free(false).or_else(|| free(true))
        }
    }

    /// Porta fisica che porta il traffico dell'interfaccia (logica o fisica).
    pub fn phys(&self, iface: usize) -> usize {
        match self.interfaces[iface].kind {
            IfaceKind::Sub { parent, .. } => parent,
            _ => iface,
        }
    }

    /// L'interfaccia è operativa (accesa e collegata)?
    pub fn iface_up(&self, iface: usize) -> bool {
        let i = &self.interfaces[iface];
        match i.kind {
            IfaceKind::Physical => i.enabled && i.link.is_some(),
            IfaceKind::Sub { parent, .. } => {
                i.enabled && self.interfaces.get(parent).is_some_and(|p| p.is_physical() && p.enabled && p.link.is_some())
            }
            IfaceKind::Svi { vlan } => i.enabled && self.vlans.contains_key(&vlan),
            IfaceKind::Wireless => i.enabled && (self.kind == DeviceKind::AccessPoint || self.state.assoc.is_some()),
        }
    }

    pub fn svi_for_vlan(&self, vlan: u16) -> Option<usize> {
        self.interfaces.iter().position(|i| i.kind == IfaceKind::Svi { vlan })
    }

    /// Indice della scheda wireless.
    pub fn wireless_iface(&self) -> Option<usize> {
        self.interfaces.iter().position(|i| i.is_wireless())
    }

    /// L'indirizzo IP appartiene a una delle interfacce operative del dispositivo?
    pub fn owns_ip(&self, ip: Ipv4Addr) -> bool {
        self.interfaces.iter().any(|i| i.enabled && i.ip.map(|c| c.addr) == Some(ip))
    }

    pub fn primary_ip(&self) -> Option<Ipv4Cidr> {
        // Preferisce le interfacce operative (es. il Wi-Fi associato di un laptop).
        let up = (0..self.interfaces.len()).filter(|i| self.iface_up(*i)).find_map(|i| self.interfaces[i].ip);
        up.or_else(|| self.interfaces.iter().find_map(|i| i.ip))
    }

    /// Primo indirizzo IPv6 globale.
    pub fn primary_ip6(&self) -> Option<Ipv6Cidr> {
        self.interfaces.iter().find_map(|i| i.ipv6.first().copied())
    }

    /// IPv6 è attivo sull'interfaccia (ha almeno il link-local)?
    pub fn ipv6_active(&self, iface: usize) -> bool {
        let i = &self.interfaces[iface];
        i.ipv6_enabled || i.ipv6_autoconfig || !i.ipv6.is_empty() || (self.kind.is_host() && i.is_nic())
    }

    /// L'indirizzo IPv6 appartiene al dispositivo (globale o link-local)?
    pub fn owns_ip6(&self, ip: Ipv6Addr) -> bool {
        (0..self.interfaces.len()).any(|n| {
            let i = &self.interfaces[n];
            i.enabled && self.ipv6_active(n) && (i.link_local6() == ip || i.ipv6.iter().any(|c| c.addr == ip))
        })
    }

    /// Crea (o restituisce) la sottointerfaccia `parent.n` di un router.
    pub fn ensure_subinterface(&mut self, parent: usize, number: u32) -> usize {
        let name = format!("{}.{number}", self.interfaces[parent].name);
        if let Some(i) = self.iface_by_name(&name) {
            return i;
        }
        let mac = self.interfaces[parent].mac;
        self.interfaces.push(Interface::new(name, mac, IfaceKind::Sub { parent, vlan: 0 }, true));
        self.interfaces.len() - 1
    }

    /// Elimina una sottointerfaccia o una SVI e aggiorna gli indici delle interfacce
    /// che seguono (genitori delle sottointerfacce, rotte RIP, pacchetti in attesa).
    pub fn remove_logical_iface(&mut self, i: usize) -> bool {
        if i >= self.interfaces.len() || self.interfaces[i].is_physical() {
            return false;
        }
        self.interfaces.remove(i);
        let shift = |x: usize| if x > i { x - 1 } else { x };
        for ifc in &mut self.interfaces {
            if let IfaceKind::Sub { parent, vlan } = ifc.kind {
                ifc.kind = IfaceKind::Sub { parent: shift(parent), vlan };
            }
        }
        let st = &mut self.state;
        st.rip_routes.retain(|r| r.iface != i);
        st.rip_routes.iter_mut().for_each(|r| r.iface = shift(r.iface));
        st.pending.retain(|p| p.iface != i);
        st.pending.iter_mut().for_each(|p| p.iface = shift(p.iface));
        st.pending6.retain(|p| p.iface != i);
        st.pending6.iter_mut().for_each(|p| p.iface = shift(p.iface));
        st.ll_iface.retain(|_, p| *p != i);
        st.ll_iface.values_mut().for_each(|p| *p = shift(*p));
        st.mac_table.retain(|_, p| *p != i);
        st.mac_table.values_mut().for_each(|p| *p = shift(*p));
        true
    }

    /// Crea (o restituisce) l'interfaccia `VlanN` di uno switch.
    pub fn ensure_svi(&mut self, vlan: u16, mac: Mac) -> usize {
        if let Some(i) = self.svi_for_vlan(vlan) {
            return i;
        }
        self.interfaces.push(Interface::new(format!("Vlan{vlan}"), mac, IfaceKind::Svi { vlan }, false));
        self.interfaces.len() - 1
    }

    /// Reti direttamente connesse (interfacce operative con IP).
    pub fn connected_routes(&self) -> Vec<RouteEntry> {
        let mut table = Vec::new();
        for (idx, iface) in self.interfaces.iter().enumerate() {
            if let (Some(ip), true) = (iface.ip, self.iface_up(idx)) {
                table.push(RouteEntry { kind: RouteKind::Connected, network: ip.as_network(), next_hop: None, iface: idx, metric: 0 });
            }
        }
        table
    }

    /// Tabella di routing calcolata: connesse + statiche + RIP + default gateway.
    /// A parità di rete vince la distanza amministrativa più bassa.
    pub fn routing_table(&self) -> Vec<RouteEntry> {
        let mut table = self.connected_routes();
        let connected = table.clone();
        let resolve = |nh: Ipv4Addr| connected.iter().find(|r| r.network.contains(nh)).map(|r| r.iface);

        if self.kind.is_router() {
            for r in &self.static_routes {
                if let Some(iface) = resolve(r.next_hop) {
                    let net = r.network.as_network();
                    if !table.iter().any(|e| e.network == net && e.kind == RouteKind::Connected) {
                        table.push(RouteEntry { kind: RouteKind::Static, network: net, next_hop: Some(r.next_hop), iface, metric: 0 });
                    }
                }
            }
            for r in &self.state.rip_routes {
                if self.iface_up(r.iface) && !table.iter().any(|e| e.network == r.network) {
                    table.push(RouteEntry {
                        kind: RouteKind::Rip,
                        network: r.network,
                        next_hop: Some(r.next_hop),
                        iface: r.iface,
                        metric: r.metric,
                    });
                }
            }
        } else if let Some(gw) = self.gateway {
            if let Some(iface) = resolve(gw) {
                table.push(RouteEntry {
                    kind: RouteKind::Default,
                    network: Ipv4Cidr::new(Ipv4Addr::UNSPECIFIED, 0),
                    next_hop: Some(gw),
                    iface,
                    metric: 0,
                });
            }
        }
        table
    }

    /// Ricerca con "longest prefix match". Restituisce (interfaccia, next hop).
    pub fn lookup_route(&self, dst: Ipv4Addr) -> Option<(usize, Ipv4Addr)> {
        self.routing_table()
            .into_iter()
            .filter(|r| r.network.contains(dst))
            .max_by_key(|r| (r.network.prefix, 255 - r.kind.distance()))
            .map(|r| (r.iface, r.next_hop.unwrap_or(dst)))
    }

    /// Tabella di routing IPv6: connesse, statiche (router) o default gateway (terminali).
    pub fn routing_table6(&self) -> Vec<RouteEntry6> {
        let mut table = Vec::new();
        for (idx, iface) in self.interfaces.iter().enumerate() {
            if !self.iface_up(idx) || !self.ipv6_active(idx) {
                continue;
            }
            for c in &iface.ipv6 {
                let net = c.as_network();
                if !table.iter().any(|e: &RouteEntry6| e.network == net && e.iface == idx) {
                    table.push(RouteEntry6 { kind: RouteKind::Connected, network: net, next_hop: None, iface: idx });
                }
            }
        }
        let connected = table.clone();
        let resolve = |nh: Ipv6Addr| connected.iter().find(|r| r.network.contains(nh)).map(|r| r.iface);
        let first_v6_up = (0..self.interfaces.len()).find(|i| self.iface_up(*i) && self.ipv6_active(*i));
        if self.kind.is_router() {
            for r in &self.ipv6_routes {
                let iface = match (&r.iface, r.next_hop) {
                    (Some(name), _) => self.iface_by_name(name).filter(|i| self.iface_up(*i)),
                    (None, Some(nh)) => resolve(nh),
                    (None, None) => None,
                };
                if let Some(iface) = iface {
                    table.push(RouteEntry6 { kind: RouteKind::Static, network: r.network.as_network(), next_hop: r.next_hop, iface });
                }
            }
        } else if let (Some(gw), Some(first)) = (self.ipv6_gateway, first_v6_up) {
            let iface = if crate::addr::is_link_local6(gw) { Some(first) } else { resolve(gw) };
            if let Some(iface) = iface {
                table.push(RouteEntry6 {
                    kind: RouteKind::Default,
                    network: Ipv6Cidr::new(Ipv6Addr::UNSPECIFIED, 0),
                    next_hop: Some(gw),
                    iface,
                });
            }
        }
        table
    }

    /// Ricerca IPv6. I link-local sono sempre "on-link" sulla prima interfaccia IPv6 attiva.
    pub fn lookup_route6(&self, dst: Ipv6Addr) -> Option<(usize, Ipv6Addr)> {
        if crate::addr::is_link_local6(dst) {
            // Un link-local si raggiunge dall'interfaccia su cui è stato sentito; altrimenti dalla prima attiva.
            if let Some(&i) = self.state.ll_iface.get(&dst).filter(|i| self.iface_up(**i) && self.ipv6_active(**i)) {
                return Some((i, dst));
            }
            return (0..self.interfaces.len()).find(|i| self.iface_up(*i) && self.ipv6_active(*i)).map(|i| (i, dst));
        }
        self.routing_table6()
            .into_iter()
            .filter(|r| r.network.contains(dst))
            .max_by_key(|r| (r.network.prefix, r.kind == RouteKind::Connected))
            .map(|r| (r.iface, r.next_hop.unwrap_or(dst)))
    }

    /// Indirizzo sorgente IPv6 da usare uscendo da `iface` verso `dst`.
    pub fn src_ip6(&self, iface: usize, dst: Ipv6Addr) -> Ipv6Addr {
        let i = &self.interfaces[iface];
        if crate::addr::is_link_local6(dst) || dst.is_multicast() {
            return i.link_local6();
        }
        i.ipv6.iter().find(|c| c.contains(dst)).or(i.ipv6.first()).map(|c| c.addr).unwrap_or_else(|| i.link_local6())
    }

    pub fn is_excluded(&self, ip: Ipv4Addr) -> bool {
        self.dhcp_excluded.iter().any(|(a, b)| (u32::from(*a)..=u32::from(*b)).contains(&u32::from(ip)))
    }

    /// Il dispositivo fa da server DHCP?
    pub fn serves_dhcp(&self) -> bool {
        !self.dhcp_pools.is_empty() && (self.kind.is_router() || self.services.dhcp)
    }
}

/// Porte fisiche libere (usata dalla GUI per la scelta delle porte).
pub fn free_ports(dev: &Device) -> Vec<(usize, String)> {
    dev.interfaces
        .iter()
        .enumerate()
        .filter(|(_, i)| i.is_cable_port() && i.link.is_none())
        .map(|(n, i)| (n, i.name.clone()))
        .collect()
}
