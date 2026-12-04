use crate::*;
use std::net::Ipv4Addr;

fn ip(s: &str) -> Ipv4Addr {
    s.parse().unwrap()
}

fn set_ip(net: &mut Network, dev: DeviceId, iface: usize, cidr: &str) {
    let d = net.device_mut(dev).unwrap();
    d.interfaces[iface].ip = Some(cidr.parse().unwrap());
    d.interfaces[iface].enabled = true;
}

fn last_ping(net: &Network) -> PingStatus {
    net.pings.last().unwrap().status.clone()
}

/// PC0 — Switch0 — PC1 sulla stessa subnet.
fn lan() -> (Network, DeviceId, DeviceId, DeviceId) {
    let mut net = Network::new();
    let pc0 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let sw = net.add_device(DeviceKind::Switch, [100.0, 0.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [200.0, 0.0]);
    net.connect_auto(pc0, sw).unwrap();
    net.connect_auto(pc1, sw).unwrap();
    set_ip(&mut net, pc0, 0, "192.168.1.10/24");
    set_ip(&mut net, pc1, 0, "192.168.1.11/24");
    (net, pc0, sw, pc1)
}

#[test]
fn names_are_unique() {
    let mut net = Network::new();
    let a = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let b = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    assert_eq!(net.device(a).unwrap().name, "PC0");
    assert_eq!(net.device(b).unwrap().name, "PC1");
}

#[test]
fn ping_same_lan_through_switch() {
    let (mut net, pc0, sw, pc1) = lan();
    net.ping(pc0, ip("192.168.1.11")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Success { ttl: 128, .. }), "{:?}", last_ping(&net));
    // Lo switch ha imparato entrambi i MAC.
    assert_eq!(net.device(sw).unwrap().state.mac_table.len(), 2);
    // Gli host hanno la cache ARP popolata.
    assert!(net.device(pc0).unwrap().state.arp_table.contains_key(&ip("192.168.1.11")));
    assert!(net.device(pc1).unwrap().state.arp_table.contains_key(&ip("192.168.1.10")));
}

#[test]
fn ping_unknown_host_times_out() {
    let (mut net, pc0, _, _) = lan();
    net.ping(pc0, ip("192.168.1.99")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
    assert!(net.is_idle());
}

#[test]
fn ping_other_subnet_without_gateway_fails() {
    let (mut net, pc0, _, _) = lan();
    net.ping(pc0, ip("10.0.0.1")).unwrap();
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
}

#[test]
fn hub_repeats_frames() {
    let mut net = Network::new();
    let a = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let h = net.add_device(DeviceKind::Hub, [0.0, 0.0]);
    let b = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let c = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    for d in [a, b, c] {
        net.connect_auto(d, h).unwrap();
    }
    set_ip(&mut net, a, 0, "10.0.0.1/8");
    set_ip(&mut net, b, 0, "10.0.0.2/8");
    set_ip(&mut net, c, 0, "10.0.0.3/8");
    net.ping(a, ip("10.0.0.2")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }));
    // C riceve anche il traffico unicast (e lo scarta).
    assert!(net.events.iter().any(|e| e.device == c && e.kind == EventKind::Dropped));
}

/// PC0 (192.168.1.0/24) — R0 — PC1 (192.168.2.0/24)
fn routed() -> (Network, DeviceId, DeviceId, DeviceId) {
    let mut net = Network::new();
    let pc0 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: pc0, iface: 0 }, Endpoint { device: r, iface: 0 }).unwrap();
    net.connect(Endpoint { device: pc1, iface: 0 }, Endpoint { device: r, iface: 1 }).unwrap();
    set_ip(&mut net, pc0, 0, "192.168.1.10/24");
    set_ip(&mut net, pc1, 0, "192.168.2.10/24");
    set_ip(&mut net, r, 0, "192.168.1.1/24");
    set_ip(&mut net, r, 1, "192.168.2.1/24");
    net.device_mut(pc0).unwrap().gateway = Some(ip("192.168.1.1"));
    net.device_mut(pc1).unwrap().gateway = Some(ip("192.168.2.1"));
    (net, pc0, r, pc1)
}

#[test]
fn router_forwards_between_subnets() {
    let (mut net, pc0, _, _) = routed();
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(100);
    // Il TTL della risposta è decrementato di uno dal router.
    assert!(matches!(last_ping(&net), PingStatus::Success { ttl: 127, .. }), "{:?}", last_ping(&net));
}

#[test]
fn router_interfaces_start_shutdown() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    assert!(net.device(r).unwrap().interfaces.iter().all(|i| !i.enabled));
}

#[test]
fn shutdown_interface_breaks_path() {
    let (mut net, pc0, r, _) = routed();
    net.device_mut(r).unwrap().interfaces[1].enabled = false;
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(100);
    match last_ping(&net) {
        PingStatus::Failed(msg) => assert!(msg.contains("unreachable"), "{msg}"),
        s => panic!("atteso fallimento, ottenuto {s:?}"),
    }
}

#[test]
fn static_routes_across_two_routers() {
    // PC0 — R0 —(10.0.0.0/30)— R1 — PC1
    let mut net = Network::new();
    let pc0 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let r0 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let r1 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let ep = |d, i| Endpoint { device: d, iface: i };
    net.connect(ep(pc0, 0), ep(r0, 0)).unwrap();
    net.connect(ep(r0, 1), ep(r1, 1)).unwrap();
    net.connect(ep(r1, 0), ep(pc1, 0)).unwrap();
    set_ip(&mut net, pc0, 0, "192.168.1.10/24");
    set_ip(&mut net, r0, 0, "192.168.1.1/24");
    set_ip(&mut net, r0, 1, "10.0.0.1/30");
    set_ip(&mut net, r1, 1, "10.0.0.2/30");
    set_ip(&mut net, r1, 0, "192.168.2.1/24");
    set_ip(&mut net, pc1, 0, "192.168.2.10/24");
    net.device_mut(pc0).unwrap().gateway = Some(ip("192.168.1.1"));
    net.device_mut(pc1).unwrap().gateway = Some(ip("192.168.2.1"));

    // Senza rotte statiche R0 risponde "unreachable".
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));

    net.device_mut(r0).unwrap().static_routes.push(StaticRoute {
        network: "192.168.2.0/24".parse().unwrap(),
        next_hop: ip("10.0.0.2"),
    });
    net.device_mut(r1).unwrap().static_routes.push(StaticRoute {
        network: "192.168.1.0/24".parse().unwrap(),
        next_hop: ip("10.0.0.1"),
    });
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { ttl: 126, .. }), "{:?}", last_ping(&net));
}

#[test]
fn routing_loop_triggers_ttl_expired() {
    let (mut net, pc0, r, _) = routed();
    // Una seconda rete con rotta che punta indietro verso PC0... simuliamo un loop
    // con due router che si rimandano il traffico.
    let r1 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    net.connect(Endpoint { device: r, iface: 2 }, Endpoint { device: r1, iface: 0 }).unwrap();
    set_ip(&mut net, r, 2, "10.0.0.1/30");
    set_ip(&mut net, r1, 0, "10.0.0.2/30");
    let dst: Ipv4Cidr = "172.16.0.0/16".parse().unwrap();
    net.device_mut(r).unwrap().static_routes.push(StaticRoute { network: dst, next_hop: ip("10.0.0.2") });
    net.device_mut(r1).unwrap().static_routes.push(StaticRoute { network: dst, next_hop: ip("10.0.0.1") });
    // Il TTL scade su R1: deve sapere come tornare a PC0 per inviare l'errore ICMP.
    net.device_mut(r1).unwrap().static_routes.push(StaticRoute {
        network: "192.168.1.0/24".parse().unwrap(),
        next_hop: ip("10.0.0.1"),
    });
    net.ping(pc0, ip("172.16.0.5")).unwrap();
    net.run_until_idle(2000);
    match last_ping(&net) {
        PingStatus::Failed(msg) => assert!(msg.contains("TTL expired"), "{msg}"),
        s => panic!("atteso TTL expired, ottenuto {s:?}"),
    }
}

#[test]
fn save_and_load_roundtrip() {
    let (net, ..) = routed();
    let json = net.to_json().unwrap();
    let mut loaded = Network::from_json(&json).unwrap();
    assert_eq!(loaded.devices.len(), 3);
    assert_eq!(loaded.links.len(), 2);
    let pc0 = loaded.device_by_name("PC0").unwrap();
    loaded.ping(pc0, ip("192.168.2.10")).unwrap();
    loaded.run_until_idle(100);
    assert!(matches!(last_ping(&loaded), PingStatus::Success { .. }));
    // Aggiungere un dispositivo dopo il caricamento non deve riusare id o MAC.
    let new = loaded.add_device(DeviceKind::Pc, [0.0, 0.0]);
    assert!(!net.devices.contains_key(&new));
}

#[test]
fn disconnect_clears_mac_table() {
    let (mut net, pc0, sw, _) = lan();
    net.ping(pc0, ip("192.168.1.11")).unwrap();
    net.run_until_idle(100);
    let link = net.device(pc0).unwrap().interfaces[0].link.unwrap();
    net.disconnect(link);
    assert_eq!(net.device(sw).unwrap().state.mac_table.len(), 1);
}

// ----------------------------------------------------------------------
// VLAN, trunk, router-on-a-stick, SVI
// ----------------------------------------------------------------------

use crate::device::{DhcpPool, PortMode};

/// Switch con PC0 e PC1 in VLAN 10, PC2 in VLAN 20.
fn vlan_lab() -> (Network, DeviceId, [DeviceId; 3]) {
    let mut net = Network::new();
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let pcs = [0, 1, 2].map(|_| net.add_device(DeviceKind::Pc, [0.0, 0.0]));
    for (i, pc) in pcs.iter().enumerate() {
        net.connect(Endpoint { device: *pc, iface: 0 }, Endpoint { device: sw, iface: i }).unwrap();
    }
    let d = net.device_mut(sw).unwrap();
    d.vlans.insert(10, "STUDENTI".into());
    d.vlans.insert(20, "DOCENTI".into());
    d.interfaces[0].switchport.access_vlan = 10;
    d.interfaces[1].switchport.access_vlan = 10;
    d.interfaces[2].switchport.access_vlan = 20;
    set_ip(&mut net, pcs[0], 0, "192.168.10.10/24");
    set_ip(&mut net, pcs[1], 0, "192.168.10.11/24");
    set_ip(&mut net, pcs[2], 0, "192.168.10.12/24");
    (net, sw, pcs)
}

#[test]
fn vlans_isolate_broadcast_domains() {
    let (mut net, _, pcs) = vlan_lab();
    net.ping(pcs[0], ip("192.168.10.11")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }));
    // Stessa subnet ma VLAN diversa: non raggiungibile.
    net.ping(pcs[0], ip("192.168.10.12")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
    // PC2 non ha mai visto l'ARP di PC0.
    assert!(!net.events.iter().any(|e| e.device == pcs[2]));
}

#[test]
fn access_port_in_missing_vlan_drops() {
    let (mut net, sw, pcs) = vlan_lab();
    net.device_mut(sw).unwrap().vlans.remove(&10);
    net.ping(pcs[0], ip("192.168.10.11")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
}

/// Router-on-a-stick: VLAN 10 e 20 instradate dalla sottointerfacce di R0.
fn router_on_a_stick() -> (Network, DeviceId, DeviceId, [DeviceId; 2]) {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let a = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let b = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: r, iface: 0 }, Endpoint { device: sw, iface: 24 }).unwrap();
    net.connect(Endpoint { device: a, iface: 0 }, Endpoint { device: sw, iface: 0 }).unwrap();
    net.connect(Endpoint { device: b, iface: 0 }, Endpoint { device: sw, iface: 1 }).unwrap();
    {
        let s = net.device_mut(sw).unwrap();
        s.vlans.insert(10, "A".into());
        s.vlans.insert(20, "B".into());
        s.interfaces[0].switchport.access_vlan = 10;
        s.interfaces[1].switchport.access_vlan = 20;
        s.interfaces[24].switchport.mode = PortMode::Trunk;
    }
    {
        let rd = net.device_mut(r).unwrap();
        rd.interfaces[0].enabled = true;
        for (n, v, ipa) in [(10u32, 10u16, "192.168.10.1/24"), (20, 20, "192.168.20.1/24")] {
            let i = rd.ensure_subinterface(0, n);
            rd.interfaces[i].kind = crate::device::IfaceKind::Sub { parent: 0, vlan: v };
            rd.interfaces[i].ip = Some(ipa.parse().unwrap());
        }
    }
    set_ip(&mut net, a, 0, "192.168.10.10/24");
    set_ip(&mut net, b, 0, "192.168.20.10/24");
    net.device_mut(a).unwrap().gateway = Some(ip("192.168.10.1"));
    net.device_mut(b).unwrap().gateway = Some(ip("192.168.20.1"));
    (net, r, sw, [a, b])
}

#[test]
fn inter_vlan_routing_router_on_a_stick() {
    let (mut net, _, _, [a, _]) = router_on_a_stick();
    net.ping(a, ip("192.168.20.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { ttl: 127, .. }), "{:?}", last_ping(&net));
    // Sul trunk i frame viaggiano con tag 802.1Q.
    assert!(net.events.iter().any(|e| e.frame.as_ref().is_some_and(|f| f.vlan == Some(20))));
}

#[test]
fn trunk_allowed_list_blocks_vlan() {
    let (mut net, _, sw, [a, _]) = router_on_a_stick();
    net.device_mut(sw).unwrap().interfaces[24].switchport.allowed = Some(vec![10]);
    net.ping(a, ip("192.168.20.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
}

#[test]
fn switch_svi_answers_ping() {
    let (mut net, _, sw, [a, _]) = router_on_a_stick();
    {
        let s = net.device_mut(sw).unwrap();
        let mac = s.interfaces[0].mac; // qualsiasi MAC diverso dagli host
        let svi = s.ensure_svi(10, Mac([0x02, 0, 0, 0, 0x99, mac.0[5]]));
        s.interfaces[svi].ip = Some("192.168.10.2/24".parse().unwrap());
        s.interfaces[svi].enabled = true;
    }
    net.ping(a, ip("192.168.10.2")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { ttl: 255, .. }), "{:?}", last_ping(&net));
}

// ----------------------------------------------------------------------
// DHCP, DNS, traceroute
// ----------------------------------------------------------------------

#[test]
fn dhcp_from_server_on_same_lan() {
    let (mut net, pc0, _, pc1) = lan();
    // PC1 diventa un server DHCP.
    let srv = pc1;
    {
        let s = net.device_mut(srv).unwrap();
        s.services.dhcp = true;
        let mut pool = DhcpPool::new("serverPool");
        pool.network = Some("192.168.1.0/24".parse().unwrap());
        pool.default_router = Some(ip("192.168.1.1"));
        pool.dns = Some(ip("192.168.1.11"));
        pool.start = Some(ip("192.168.1.100"));
        s.dhcp_pools.push(pool);
    }
    net.dhcp_request(pc0, 0);
    net.run_until_idle(100);
    let d = net.device(pc0).unwrap();
    assert_eq!(d.interfaces[0].ip, Some("192.168.1.100/24".parse().unwrap()));
    assert_eq!(d.gateway, Some(ip("192.168.1.1")));
    assert_eq!(d.dns_server, Some(ip("192.168.1.11")));
    assert_eq!(net.device(srv).unwrap().dhcp_leases.len(), 1);
}

#[test]
fn dhcp_without_server_gives_apipa() {
    let (mut net, pc0, _, _) = lan();
    net.dhcp_request(pc0, 0);
    net.run_until_idle(100);
    let ip0 = net.device(pc0).unwrap().interfaces[0].ip.unwrap();
    assert_eq!(ip0.addr.octets()[..2], [169, 254]);
}

#[test]
fn dhcp_relay_with_helper_address() {
    // PC0 (DHCP) — R0 — Server (192.168.2.100) con pool per 192.168.1.0/24
    let (mut net, pc0, r, srv) = routed();
    net.device_mut(r).unwrap().interfaces[0].helper = Some(ip("192.168.2.10"));
    {
        let s = net.device_mut(srv).unwrap();
        s.services.dhcp = true;
        let mut pool = DhcpPool::new("LAN1");
        pool.network = Some("192.168.1.0/24".parse().unwrap());
        pool.default_router = Some(ip("192.168.1.1"));
        s.dhcp_pools.push(pool);
    }
    net.dhcp_request(pc0, 0);
    net.run_until_idle(200);
    let d = net.device(pc0).unwrap();
    assert_eq!(d.interfaces[0].ip, Some("192.168.1.2/24".parse().unwrap()), "{:?}", d.state.dhcp);
    // E ora la connettività funziona.
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }));
}

#[test]
fn router_dhcp_pool_with_exclusions() {
    let (mut net, pc0, r, _) = routed();
    {
        let rd = net.device_mut(r).unwrap();
        let mut pool = DhcpPool::new("LAN1");
        pool.network = Some("192.168.1.0/24".parse().unwrap());
        pool.default_router = Some(ip("192.168.1.1"));
        rd.dhcp_pools.push(pool);
        rd.dhcp_excluded.push((ip("192.168.1.1"), ip("192.168.1.9")));
    }
    net.dhcp_request(pc0, 0);
    net.run_until_idle(200);
    assert_eq!(net.device(pc0).unwrap().interfaces[0].ip, Some("192.168.1.10/24".parse().unwrap()));
}

#[test]
fn dns_resolution_and_ping_by_name() {
    let (mut net, pc0, _, pc1) = routed();
    {
        let s = net.device_mut(pc1).unwrap();
        s.services.dns = true;
        s.dns_records.push(("www.scuola.it".into(), ip("192.168.2.10")));
    }
    net.device_mut(pc0).unwrap().dns_server = Some(ip("192.168.2.10"));
    assert_eq!(net.resolve_blocking(pc0, "WWW.scuola.it"), Ok(ip("192.168.2.10").into()));
    assert!(net.resolve_blocking(pc0, "nonesiste.it").is_err());
}

#[test]
fn traceroute_lists_each_hop() {
    let (mut net, pc0, _, _) = routed();
    let hops = net.traceroute(pc0, ip("192.168.2.10"), 30).unwrap();
    assert_eq!(hops.len(), 2);
    assert_eq!(hops[0].from, Some(ip("192.168.1.1").into()));
    assert_eq!(hops[1].from, Some(ip("192.168.2.10").into()));
    assert!(hops[1].reached);
}

// ----------------------------------------------------------------------
// CLI in stile IOS e prompt dei comandi
// ----------------------------------------------------------------------

use crate::cli::{CliMode, CliSession};

fn cli(net: &mut Network, dev: DeviceId, s: &mut CliSession, lines: &str) -> String {
    let mut out = String::new();
    for l in lines.lines() {
        out.push_str(&s.execute(net, dev, l));
        out.push('\n');
    }
    out
}

#[test]
fn cli_configures_router_with_abbreviations() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let pc = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: pc, iface: 0 }, Endpoint { device: r, iface: 0 }).unwrap();
    set_ip(&mut net, pc, 0, "192.168.1.10/24");
    net.device_mut(pc).unwrap().gateway = Some(ip("192.168.1.1"));

    let mut s = CliSession::new();
    assert_eq!(s.prompt(&net, r), "Router0>");
    let out = cli(&mut net, r, &mut s, "en\nconf t\nhostname R1\nint g0/0\nip add 192.168.1.1 255.255.255.0\nno sh\nend");
    assert!(!out.contains('%'), "{out}");
    assert_eq!(s.mode, CliMode::Enable);
    assert_eq!(s.prompt(&net, r), "R1#");
    let d = net.device(r).unwrap();
    assert_eq!(d.interfaces[0].ip, Some("192.168.1.1/24".parse().unwrap()));
    assert!(d.interfaces[0].enabled);

    let brief = s.execute(&mut net, r, "sh ip int br");
    assert!(brief.contains("GigabitEthernet0/0") && brief.contains("192.168.1.1") && brief.contains("up"), "{brief}");
    let route = s.execute(&mut net, r, "show ip route");
    assert!(route.contains("C    192.168.1.0/24 is directly connected"), "{route}");
    let ping = s.execute(&mut net, r, "ping 192.168.1.10");
    assert!(ping.contains("!!!!!") && ping.contains("100 percent"), "{ping}");
    let run = s.execute(&mut net, r, "show run");
    assert!(run.contains("hostname R1") && run.contains("ip address 192.168.1.1 255.255.255.0"), "{run}");
}

#[test]
fn cli_errors_and_help() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    assert!(s.execute(&mut net, r, "configure terminal").contains("Invalid"));
    assert!(s.execute(&mut net, r, "?").contains("enable"));
    s.execute(&mut net, r, "enable");
    assert!(s.execute(&mut net, r, "co").contains("Ambiguous"));
    s.execute(&mut net, r, "conf t");
    assert!(s.execute(&mut net, r, "int g0/0").is_empty());
    assert!(s.execute(&mut net, r, "ip address 10.0.0.0 255.0.0.0").contains('%')); // indirizzo di rete
    // Comando globale dentro config-if: torna a config.
    s.execute(&mut net, r, "hostname X");
    assert_eq!(net.device(r).unwrap().name, "X");
    // do in configurazione
    assert!(s.execute(&mut net, r, "do show ip int brief").contains("Interface"));
}

#[test]
fn cli_enable_secret_and_banner() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    cli(&mut net, r, &mut s, "en\nconf t\nenable secret cisco\nbanner motd #Accesso riservato#\nend\ndisable");
    assert!(s.greeting(&net, r).contains("Accesso riservato"));
    s.execute(&mut net, r, "enable");
    assert_eq!(s.prompt(&net, r), "Password: ");
    s.execute(&mut net, r, "sbagliata");
    assert_eq!(s.mode, CliMode::User);
    s.execute(&mut net, r, "enable");
    s.execute(&mut net, r, "cisco");
    assert_eq!(s.mode, CliMode::Enable);
}

#[test]
fn cli_builds_router_on_a_stick_and_vlans() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let a = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let b = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: r, iface: 0 }, Endpoint { device: sw, iface: 24 }).unwrap();
    net.connect(Endpoint { device: a, iface: 0 }, Endpoint { device: sw, iface: 0 }).unwrap();
    net.connect(Endpoint { device: b, iface: 0 }, Endpoint { device: sw, iface: 1 }).unwrap();
    set_ip(&mut net, a, 0, "192.168.10.10/24");
    set_ip(&mut net, b, 0, "192.168.20.10/24");
    net.device_mut(a).unwrap().gateway = Some(ip("192.168.10.1"));
    net.device_mut(b).unwrap().gateway = Some(ip("192.168.20.1"));

    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        sw,
        &mut s,
        "en\nconf t\nvlan 10\nname STUDENTI\nvlan 20\nname DOCENTI\nexit\nint fa0/1\nswitchport mode access\nswitchport access vlan 10\n\
         int fa0/2\nsw acc vl 20\nint g0/1\nswitchport mode trunk\nend",
    );
    assert!(!out.contains("% Invalid"), "{out}");
    let vl = s.execute(&mut net, sw, "show vlan brief");
    assert!(vl.contains("STUDENTI") && vl.contains("Fa0/1"), "{vl}");
    assert!(s.execute(&mut net, sw, "show interfaces trunk").contains("Gi0/1"));

    let mut rs = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut rs,
        "en\nconf t\nint g0/0\nno shut\nint g0/0.10\nencapsulation dot1Q 10\nip address 192.168.10.1 255.255.255.0\n\
         int g0/0.20\nencapsulation dot1q 20\nip address 192.168.20.1 255.255.255.0\nend",
    );
    assert!(!out.contains('%'), "{out}");
    assert_eq!(rs.prompt(&net, r), "Router0#");
    net.ping(a, ip("192.168.20.10")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
}

#[test]
fn cli_interface_range_and_dhcp_pool() {
    let mut net = Network::new();
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let mut s = CliSession::new();
    cli(&mut net, sw, &mut s, "en\nconf t\nint range fa0/1 - 5, fa0/10\nswitchport access vlan 30\nshutdown\nend");
    let d = net.device(sw).unwrap();
    assert!((0..5).chain([9]).all(|i| d.interfaces[i].switchport.access_vlan == 30 && !d.interfaces[i].enabled));
    assert!(d.interfaces[5].enabled);
    assert!(d.vlans.contains_key(&30));

    let (mut net, pc0, r, _) = routed();
    let mut rs = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut rs,
        "en\nconf t\nip dhcp excluded-address 192.168.1.1 192.168.1.20\nip dhcp pool LAN1\nnetwork 192.168.1.0 255.255.255.0\n\
         default-router 192.168.1.1\ndns-server 8.8.8.8\nend",
    );
    assert!(!out.contains('%'), "{out}");
    net.dhcp_request(pc0, 0);
    net.run_until_idle(200);
    assert_eq!(net.device(pc0).unwrap().interfaces[0].ip, Some("192.168.1.21/24".parse().unwrap()));
    assert!(rs.execute(&mut net, r, "show ip dhcp binding").contains("192.168.1.21"));
}

#[test]
fn cli_static_route_and_traceroute() {
    let (mut net, pc0, r, _) = routed();
    let mut s = CliSession::new();
    cli(&mut net, r, &mut s, "en\nconf t\nip route 10.0.0.0 255.0.0.0 192.168.2.10\nend");
    assert!(s.execute(&mut net, r, "show ip route").contains("S    10.0.0.0/8 [1/0] via 192.168.2.10"));
    cli(&mut net, r, &mut s, "conf t\nno ip route 10.0.0.0 255.0.0.0 192.168.2.10\nend");
    assert!(net.device(r).unwrap().static_routes.is_empty());
    let out = crate::hostcmd::run_host_command(&mut net, pc0, "tracert 192.168.2.10");
    assert!(out.contains("192.168.1.1") && out.contains("Rilevazione completata"), "{out}");
}

#[test]
fn host_prompt_commands() {
    let (mut net, pc0, ..) = routed();
    use crate::hostcmd::run_host_command as run;
    let out = run(&mut net, pc0, "ping 192.168.2.10");
    assert!(out.contains("Ricevuti = 4"), "{out}");
    assert!(run(&mut net, pc0, "arp -a").contains("192.168.1.1"));
    assert!(run(&mut net, pc0, "ipconfig").contains("192.168.1.10"));
    assert!(run(&mut net, pc0, "ipconfig /all").contains("MAC"));
    let out = run(&mut net, pc0, "ping 10.9.9.9");
    assert!(out.contains("non raggiungibile") && out.contains("Persi = 4"), "{out}");
    assert!(run(&mut net, pc0, "pippo").contains("non è riconosciuto"));
}

// ----------------------------------------------------------------------
// Cavi seriali e fibra
// ----------------------------------------------------------------------

use crate::sim::CableKind;

#[test]
fn router_to_router_uses_serial_backbone() {
    let mut net = Network::new();
    let r0 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let r1 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let pc = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let l = net.connect_auto(r0, r1).unwrap();
    let link = &net.links[&l];
    assert_eq!(link.cable, CableKind::Serial);
    assert!(net.devices[&r0].interfaces[link.a.iface].name.starts_with("Serial"));
    // Un PC verso un router usa una porta Ethernet e il cavo incrociato.
    let l2 = net.connect_auto(pc, r0).unwrap();
    assert_eq!(net.links[&l2].cable, CableKind::CopperCross);
    // Seriale ↔ Ethernet non è ammesso, la fibra solo su porte Gigabit.
    let se = net.devices[&r0].iface_by_name("se0/0/1").unwrap();
    let pc2 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    assert!(net.connect(Endpoint { device: r0, iface: se }, Endpoint { device: pc2, iface: 0 }).is_err());
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let gi = net.devices[&sw].iface_by_name("gi0/1").unwrap();
    let fa = net.devices[&sw].iface_by_name("fa0/1").unwrap();
    assert!(net.connect_with(Endpoint { device: pc2, iface: 0 }, Endpoint { device: sw, iface: fa }, Some(CableKind::Fiber)).is_err());
    let r0g = net.devices[&r0].iface_by_name("g0/2").unwrap();
    assert!(net.connect_with(Endpoint { device: r0, iface: r0g }, Endpoint { device: sw, iface: gi }, Some(CableKind::Fiber)).is_ok());
}

/// PC0 — R0 =seriale= R1 =seriale= R2 — PC1, configurati da CLI.
fn three_routers() -> (Network, DeviceId, [DeviceId; 3], DeviceId) {
    let mut net = Network::new();
    let pc0 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let r: [DeviceId; 3] = std::array::from_fn(|_| net.add_device(DeviceKind::Router, [0.0, 0.0]));
    let pc1 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect_auto(pc0, r[0]).unwrap();
    net.connect_auto(r[0], r[1]).unwrap(); // R0 Se0/0/0 — R1 Se0/0/0
    net.connect_auto(r[1], r[2]).unwrap(); // R1 Se0/0/1 — R2 Se0/0/0
    net.connect_auto(r[2], pc1).unwrap();
    set_ip(&mut net, pc0, 0, "192.168.1.10/24");
    set_ip(&mut net, pc1, 0, "192.168.3.10/24");
    net.device_mut(pc0).unwrap().gateway = Some(ip("192.168.1.1"));
    net.device_mut(pc1).unwrap().gateway = Some(ip("192.168.3.1"));
    let mut s = CliSession::new();
    cli(&mut net, r[0], &mut s, "en\nconf t\nint g0/0\nip add 192.168.1.1 255.255.255.0\nno sh\nint s0/0/0\nip add 10.0.0.1 255.255.255.252\nclock rate 64000\nno sh\nend");
    let mut s = CliSession::new();
    cli(&mut net, r[1], &mut s, "en\nconf t\nint s0/0/0\nip add 10.0.0.2 255.255.255.252\nno sh\nint s0/0/1\nip add 10.0.0.5 255.255.255.252\nno sh\nend");
    let mut s = CliSession::new();
    cli(&mut net, r[2], &mut s, "en\nconf t\nint s0/0/0\nip add 10.0.0.6 255.255.255.252\nno sh\nint g0/0\nip add 192.168.3.1 255.255.255.0\nno sh\nend");
    (net, pc0, r, pc1)
}

#[test]
fn serial_link_carries_traffic_without_arp() {
    let (mut net, _, r, _) = three_routers();
    let mut s = CliSession::new();
    let out = cli(&mut net, r[0], &mut s, "en\nping 10.0.0.2");
    assert!(out.contains("Success rate is 100 percent"), "{out}");
    // Sul seriale non c'è ARP e i frame viaggiano in HDLC.
    assert!(net.devices[&r[0]].state.arp_table.is_empty());
    assert!(net.events.iter().any(|e| e.frame.as_ref().is_some_and(|f| f.hdlc)));
}

#[test]
fn rip_v2_converges_across_three_routers() {
    let (mut net, pc0, r, _) = three_routers();
    net.ping(pc0, ip("192.168.3.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)), "senza routing non deve funzionare");

    for (dev, nets) in [(r[0], "192.168.1.0\nnetwork 10.0.0.0"), (r[1], "10.0.0.0"), (r[2], "10.0.0.0\nnetwork 192.168.3.0")] {
        let mut s = CliSession::new();
        let out = cli(&mut net, dev, &mut s, &format!("en\nconf t\nrouter rip\nversion 2\nno auto-summary\nnetwork {nets}\nend"));
        assert!(!out.contains('%'), "{out}");
    }
    let mut s = CliSession::new();
    let route = cli(&mut net, r[0], &mut s, "en\nshow ip route");
    assert!(route.contains("R    192.168.3.0/24 [120/2] via 10.0.0.2"), "{route}");
    assert!(route.contains("R    10.0.0.4/30 [120/1]"), "{route}");
    let proto = cli(&mut net, r[0], &mut s, "show ip protocols");
    assert!(proto.contains("send version 2, receive version 2") && proto.contains("10.0.0.2"), "{proto}");
    let run = cli(&mut net, r[0], &mut s, "show run");
    assert!(run.contains("router rip\n version 2\n network 192.168.1.0\n network 10.0.0.0\n no auto-summary"), "{run}");

    let mut h = String::new();
    h.push_str(&crate::hostcmd::run_host_command(&mut net, pc0, "ping 192.168.3.10"));
    assert!(h.contains("Ricevuti = 4"), "{h}");

    // Spegnendo il collegamento centrale le rotte RIP spariscono.
    let mut s = CliSession::new();
    cli(&mut net, r[1], &mut s, "en\nconf t\nint s0/0/1\nshutdown\nend");
    net.converge();
    assert!(net.devices[&r[0]].lookup_route(ip("192.168.3.10")).is_none());
}

#[test]
fn rip_version_mismatch_is_ignored() {
    let (mut net, _, r, _) = three_routers();
    let mut s = CliSession::new();
    cli(&mut net, r[0], &mut s, "en\nconf t\nrouter rip\nversion 2\nnetwork 10.0.0.0\nnetwork 192.168.1.0\nend");
    let mut s = CliSession::new();
    cli(&mut net, r[1], &mut s, "en\nconf t\nrouter rip\nversion 1\nnetwork 10.0.0.0\nend");
    net.converge();
    assert!(net.devices[&r[1]].state.rip_routes.is_empty());
    assert!(net.events.iter().any(|e| e.info.contains("ignorato")));
}

// ----------------------------------------------------------------------
// ACL
// ----------------------------------------------------------------------

#[test]
fn standard_acl_blocks_source_network() {
    let (mut net, pc0, r, pc1) = routed();
    let pc2 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: pc2, iface: 0 }, Endpoint { device: r, iface: 2 }).unwrap();
    set_ip(&mut net, r, 2, "172.16.0.1/16");
    set_ip(&mut net, pc2, 0, "172.16.0.10/16");
    net.device_mut(pc2).unwrap().gateway = Some(ip("172.16.0.1"));
    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut s,
        "en\nconf t\naccess-list 10 deny 192.168.1.0 0.0.0.255\naccess-list 10 permit any\nint g0/1\nip access-group 10 out\nend",
    );
    assert!(!out.contains('%'), "{out}");
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    match last_ping(&net) {
        PingStatus::Failed(m) => assert!(m.contains("prohibited"), "{m}"),
        st => panic!("{st:?}"),
    }
    net.ping(pc2, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    let acl = cli(&mut net, r, &mut s, "show access-lists");
    assert!(acl.contains("10 deny 192.168.1.0 0.0.0.255 (1 match(es))"), "{acl}");
    assert!(acl.contains("20 permit any (1 match(es))"), "{acl}");
    let _ = pc1;
}

#[test]
fn extended_named_acl_filters_icmp_echo() {
    let (mut net, pc0, r, pc1) = routed();
    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut s,
        "en\nconf t\nip access-list extended NO-PING\n 10 deny icmp host 192.168.1.10 192.168.2.0 0.0.0.255 echo\n permit ip any any\nexit\nint g0/0\nip access-group NO-PING in\nend",
    );
    assert!(!out.contains('%'), "{out}");
    net.ping(pc0, ip("192.168.2.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
    // Il traffico nell'altro verso passa: la risposta (echo-reply) non è bloccata.
    net.ping(pc1, ip("192.168.1.10")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    let run = cli(&mut net, r, &mut s, "show run");
    assert!(run.contains("ip access-list extended NO-PING\n 10 deny icmp host 192.168.1.10 192.168.2.0 0.0.0.255 echo"), "{run}");
    assert!(run.contains(" ip access-group NO-PING in"), "{run}");
}

// ----------------------------------------------------------------------
// NAT / PAT
// ----------------------------------------------------------------------

/// LAN 192.168.1.0/24 — R0 (NAT) —(200.0.0.0/30)— ISP — Server 8.8.8.0/24. L'ISP non conosce le reti private.
fn nat_lab() -> (Network, [DeviceId; 2], DeviceId, DeviceId, DeviceId) {
    let mut net = Network::new();
    let pcs: [DeviceId; 2] = std::array::from_fn(|_| net.add_device(DeviceKind::Pc, [0.0, 0.0]));
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let r0 = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let isp = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let srv = net.add_device(DeviceKind::Server, [0.0, 0.0]);
    for (i, pc) in pcs.iter().enumerate() {
        net.connect_auto(*pc, sw).unwrap();
        set_ip(&mut net, *pc, 0, &format!("192.168.1.{}/24", 10 + i));
        net.device_mut(*pc).unwrap().gateway = Some(ip("192.168.1.1"));
    }
    net.connect_auto(sw, r0).unwrap();
    net.connect_auto(r0, isp).unwrap();
    net.connect_auto(srv, isp).unwrap();
    set_ip(&mut net, srv, 0, "8.8.8.8/24");
    net.device_mut(srv).unwrap().gateway = Some(ip("8.8.8.1"));
    let mut s = CliSession::new();
    cli(&mut net, isp, &mut s, "en\nconf t\nint s0/0/0\nip add 200.0.0.2 255.255.255.252\nno sh\nint g0/0\nip add 8.8.8.1 255.255.255.0\nno sh\nend");
    let mut s = CliSession::new();
    cli(&mut net, r0, &mut s, "en\nconf t\nint g0/0\nip add 192.168.1.1 255.255.255.0\nip nat inside\nno sh\nint s0/0/0\nip add 200.0.0.1 255.255.255.252\nip nat outside\nno sh\nexit\nip route 0.0.0.0 0.0.0.0 200.0.0.2\nend");
    (net, pcs, r0, isp, srv)
}

#[test]
fn pat_overload_on_outside_interface() {
    let (mut net, pcs, r0, _, _) = nat_lab();
    net.ping(pcs[0], ip("8.8.8.8")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)), "senza NAT l'ISP non sa tornare");
    let mut s = CliSession::new();
    let out = cli(&mut net, r0, &mut s, "en\nconf t\naccess-list 1 permit 192.168.1.0 0.0.0.255\nip nat inside source list 1 interface s0/0/0 overload\nend");
    assert!(!out.contains('%'), "{out}");
    for pc in pcs {
        net.ping(pc, ip("8.8.8.8")).unwrap();
        net.run_until_idle(300);
        assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    }
    let tr = cli(&mut net, r0, &mut s, "show ip nat translations");
    assert!(tr.contains("icmp 200.0.0.1:") && tr.contains("192.168.1.10:") && tr.contains("192.168.1.11:"), "{tr}");
    assert_eq!(net.devices[&r0].state.nat_table.len(), 2);
}

#[test]
fn static_nat_allows_inbound_ping() {
    let (mut net, pcs, r0, _, srv) = nat_lab();
    let mut s = CliSession::new();
    cli(&mut net, r0, &mut s, "en\nconf t\nip nat inside source static 192.168.1.10 200.0.0.3\nend");
    // L'ISP raggiunge 200.0.0.3 perché R0 risponde all'ARP... sul seriale l'ARP non serve: basta la rotta.
    net.ping(srv, ip("200.0.0.3")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    net.ping(pcs[0], ip("8.8.8.8")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    // PC1 non ha una traduzione: il server non sa rispondergli.
    net.ping(pcs[1], ip("8.8.8.8")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
}

#[test]
fn dynamic_nat_pool() {
    let (mut net, pcs, r0, _, _) = nat_lab();
    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        r0,
        &mut s,
        "en\nconf t\nip nat pool PUB 200.0.0.1 200.0.0.1 netmask 255.255.255.252\naccess-list 1 permit 192.168.1.0 0.0.0.255\nip nat inside source list 1 pool PUB\nend",
    );
    assert!(!out.contains('%'), "{out}");
    net.ping(pcs[0], ip("8.8.8.8")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    // Pool di un solo indirizzo senza overload: il secondo PC resta senza traduzione.
    net.ping(pcs[1], ip("8.8.8.8")).unwrap();
    net.run_until_idle(300);
    assert!(matches!(last_ping(&net), PingStatus::Failed(_)));
    assert!(net.events.iter().any(|e| e.info.contains("esaurito")));
}

// ----------------------------------------------------------------------
// IPv6
// ----------------------------------------------------------------------

#[test]
fn ipv6_static_and_slaac_through_router() {
    let mut net = Network::new();
    let pc0 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect_auto(pc0, r).unwrap();
    net.connect_auto(pc1, r).unwrap();
    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut s,
        "en\nconf t\nipv6 unicast-routing\nint g0/0\nipv6 address 2001:db8:1::1/64\nno sh\nint g0/1\nipv6 address 2001:db8:2::1/64\nno sh\nend",
    );
    assert!(!out.contains('%'), "{out}");
    // PC0: statico. PC1: automatico (SLAAC).
    {
        let d = net.device_mut(pc0).unwrap();
        d.interfaces[0].ipv6.push("2001:db8:1::10/64".parse().unwrap());
        d.ipv6_gateway = Some("2001:db8:1::1".parse().unwrap());
    }
    net.ipv6_autoconfig(pc1, 0);
    net.run_until_idle(100);
    let pc1_ip = net.devices[&pc1].interfaces[0].ipv6.first().copied().expect("SLAAC");
    assert!(pc1_ip.to_string().starts_with("2001:db8:2:0:"), "{pc1_ip}");
    assert!(net.devices[&pc1].ipv6_gateway.is_some_and(crate::addr::is_link_local6));

    let out = crate::hostcmd::run_host_command(&mut net, pc0, &format!("ping {}", pc1_ip.addr));
    assert!(out.contains("Ricevuti = 4"), "{out}");
    assert!(net.devices[&pc0].state.nd_table.len() >= 1);
    let tr = crate::hostcmd::run_host_command(&mut net, pc0, &format!("tracert {}", pc1_ip.addr));
    assert!(tr.contains("2001:db8:1::1") && tr.contains("Rilevazione completata"), "{tr}");
    let rt = cli(&mut net, r, &mut s, "show ipv6 route");
    assert!(rt.contains("C   2001:DB8:1::/64"), "{rt}");

    // Senza ipv6 unicast-routing il router non inoltra.
    cli(&mut net, r, &mut s, "conf t\nno ipv6 unicast-routing\nend");
    let out = crate::hostcmd::run_host_command(&mut net, pc0, &format!("ping {}", pc1_ip.addr));
    assert!(out.contains("Ricevuti = 0"), "{out}");
}

// ----------------------------------------------------------------------
// Wireless
// ----------------------------------------------------------------------

#[test]
fn wireless_clients_join_ap_and_get_dhcp() {
    let mut net = Network::new();
    let srv = net.add_device(DeviceKind::Server, [0.0, 0.0]);
    let sw = net.add_device(DeviceKind::Switch, [100.0, 0.0]);
    let ap = net.add_device(DeviceKind::AccessPoint, [200.0, 0.0]);
    let phone = net.add_device(DeviceKind::Smartphone, [300.0, 100.0]);
    let laptop = net.add_device(DeviceKind::Laptop, [250.0, -100.0]);
    let far = net.add_device(DeviceKind::Smartphone, [2000.0, 2000.0]);
    net.connect_auto(srv, sw).unwrap();
    net.connect_auto(ap, sw).unwrap();
    set_ip(&mut net, srv, 0, "192.168.10.1/24");
    {
        let d = net.device_mut(srv).unwrap();
        d.services.dhcp = true;
        let mut p = crate::device::DhcpPool::new("wifi");
        p.network = Some("192.168.10.0/24".parse().unwrap());
        p.start = Some(ip("192.168.10.100"));
        d.dhcp_pools.push(p);
    }
    // Lo smartphone chiede da solo l'indirizzo appena si associa (insieme a un secondo telefono).
    let phone2 = net.add_device(DeviceKind::Smartphone, [320.0, 120.0]);
    net.converge();
    let ph2_ip = net.devices[&phone2].interfaces[0].ip.expect("DHCP");
    assert!(!ph2_ip.addr.is_link_local(), "richieste contemporanee: {ph2_ip}");
    assert_eq!(net.devices[&phone].state.assoc, Some(ap));
    assert_eq!(net.devices[&far].state.assoc, None);
    let ph_ip = net.devices[&phone].interfaces[0].ip.expect("DHCP via Wi-Fi");
    assert!([ip("192.168.10.100"), ip("192.168.10.101")].contains(&ph_ip.addr));
    assert_ne!(ph_ip.addr, ph2_ip.addr);

    // Il laptop usa la scheda Wi-Fi con IP statico.
    let wl = net.devices[&laptop].wireless_iface().unwrap();
    set_ip(&mut net, laptop, wl, "192.168.10.50/24");
    net.ping(laptop, ph_ip.addr).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    net.ping(laptop, ip("192.168.10.1")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));

    // Con WPA2 e chiave sbagliata il laptop si disassocia.
    {
        let d = net.device_mut(ap).unwrap();
        d.wifi.security = crate::device::WifiSecurity::Wpa2Psk;
        d.wifi.key = "segreta123".into();
    }
    {
        let d = net.device_mut(laptop).unwrap();
        d.wifi.security = crate::device::WifiSecurity::Wpa2Psk;
        d.wifi.key = "sbagliata".into();
    }
    net.converge();
    assert_eq!(net.devices[&laptop].state.assoc, None);
    net.device_mut(laptop).unwrap().wifi.key = "segreta123".into();
    net.converge();
    assert_eq!(net.devices[&laptop].state.assoc, Some(ap));
    let out = crate::hostcmd::run_host_command(&mut net, laptop, "ipconfig");
    assert!(out.contains("connesso a \"Default\""), "{out}");
}

// ----------------------------------------------------------------------
// Spanning Tree e protezione dalle tempeste di broadcast
// ----------------------------------------------------------------------

#[test]
fn stp_blocks_parallel_links_and_triangle() {
    let mut net = Network::new();
    let pc1 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let pc2 = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let a = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let b = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let c = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    net.connect_auto(pc1, a).unwrap();
    net.connect_auto(pc2, c).unwrap();
    for _ in 0..3 {
        net.connect_auto(a, b).unwrap();
    }
    net.connect_auto(b, c).unwrap();
    net.connect_auto(c, a).unwrap();
    set_ip(&mut net, pc1, 0, "10.0.0.1/24");
    set_ip(&mut net, pc2, 0, "10.0.0.2/24");
    net.ping(pc1, ip("10.0.0.2")).unwrap();
    net.run_until_idle(crate::sim::REALTIME_MAX_TICKS);
    assert!(net.is_idle());
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
    // 5 collegamenti tra switch, 3 switch: 3 porte bloccate.
    assert_eq!(net.stp_blocked.len(), 3);
    // Ping verso un indirizzo inesistente: l'ARP in broadcast termina.
    net.ping(pc1, ip("10.0.0.99")).unwrap();
    net.run_until_idle(crate::sim::REALTIME_MAX_TICKS);
    assert!(net.is_idle());
}

#[test]
fn hub_loop_storm_is_stopped() {
    let mut net = Network::new();
    let pc = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    let h1 = net.add_device(DeviceKind::Hub, [0.0, 0.0]);
    let h2 = net.add_device(DeviceKind::Hub, [0.0, 0.0]);
    net.connect_auto(pc, h1).unwrap();
    net.connect_auto(h1, h2).unwrap();
    net.connect_auto(h1, h2).unwrap();
    set_ip(&mut net, pc, 0, "10.0.0.1/24");
    net.ping(pc, ip("10.0.0.2")).unwrap();
    net.run_until_idle(crate::sim::REALTIME_MAX_TICKS);
    assert!(net.is_idle());
    assert!(net.events.len() <= crate::sim::MAX_EVENTS);
}

#[test]
fn cli_no_interface_keeps_indices_valid() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    // Uscita dalla modalità d'interfaccia dopo la rimozione: nessun crash.
    cli(&mut net, r, &mut s, "enable\nconf t\nint g0/0.10\nencapsulation dot1q 10\nint g0/0.20\nencapsulation dot1q 20\nno interface g0/0.10\nip address 10.0.0.1 255.255.255.0");
    assert!(s.prompt(&net, r).ends_with("(config)#"));
    let d = &net.devices[&r];
    let i20 = d.iface_by_name("GigabitEthernet0/0.20").unwrap();
    assert_eq!(d.interfaces[i20].kind, crate::device::IfaceKind::Sub { parent: 0, vlan: 20 });
    // Le sotto-sottointerfacce non esistono.
    let out = cli(&mut net, r, &mut s, "int g0/0.20.5");
    assert!(out.contains('%'), "{out}");
    // SVI e VLAN fuori intervallo rifiutate.
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let mut s2 = CliSession::new();
    let out = cli(&mut net, sw, &mut s2, "enable\nconf t\nint vlan 0\nint fa0/1\nswitchport trunk native vlan 9999");
    assert!(out.matches('%').count() >= 2, "{out}");
}

#[test]
fn acl_sequence_numbers_and_empty_acl() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    cli(&mut net, r, &mut s, "enable\nconf t\nip access-list extended X\n10 permit ip any any\n5 deny icmp any any\nno 10\n20 permit udp any any");
    let acl = &net.devices[&r].acls["X"];
    assert_eq!(acl.rules.len(), 2);
    assert!(!acl.rules[0].permit && acl.seq(0) == 5);
    assert_eq!(acl.seq(1), 20);
    // ACL con solo un remark: non blocca nulla.
    cli(&mut net, r, &mut s, "exit\nip access-list standard E\nremark solo commento");
    assert!(net.devices[&r].acls["E"].is_empty());
}

#[test]
fn corrupted_file_is_repaired_or_rejected() {
    let (mut net, a, b, _) = lan();
    net.ping(a, ip("192.168.1.11")).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&net.to_json().unwrap()).unwrap();
    // Cavo verso una porta inesistente e contatori all'indietro.
    v["network"]["links"]["0"]["a"]["iface"] = 99.into();
    v["network"]["next_device_id"] = 0.into();
    v["network"]["next_link_id"] = 0.into();
    let mut loaded = Network::from_json(&v.to_string()).unwrap();
    assert!(!loaded.links.contains_key(&0));
    let id = loaded.add_device(DeviceKind::Pc, [0.0, 0.0]);
    assert!(loaded.devices.len() == net.devices.len() + 1, "il nuovo dispositivo non deve sovrascriverne uno");
    loaded.ping(id, ip("192.168.1.11")).ok();
    loaded.run_until_idle(crate::sim::REALTIME_MAX_TICKS);
    // Porta madre non valida: file rifiutato con un messaggio.
    let mut v: serde_json::Value = serde_json::from_str(&net.to_json().unwrap()).unwrap();
    let ifs = v["network"]["devices"][b.to_string()]["interfaces"].as_array_mut().unwrap();
    let mut sub = ifs[0].clone();
    sub["kind"] = serde_json::json!({"Sub": {"parent": 42, "vlan": 10}});
    ifs.push(sub);
    assert!(Network::from_json(&v.to_string()).is_err());
}

#[test]
fn device_can_reach_its_own_address() {
    let (mut net, a, _, _) = lan();
    net.ping(a, ip("192.168.1.10")).unwrap();
    net.run_until_idle(100);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
}

#[test]
fn router_on_a_stick_native_vlan_1() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let pc = net.add_device(DeviceKind::Pc, [0.0, 0.0]);
    net.connect(Endpoint { device: r, iface: 0 }, Endpoint { device: sw, iface: 24 }).unwrap();
    net.connect(Endpoint { device: pc, iface: 0 }, Endpoint { device: sw, iface: 0 }).unwrap();
    let mut s = CliSession::new();
    cli(&mut net, sw, &mut s, "enable\nconf t\nint g0/1\nswitchport mode trunk");
    let mut s = CliSession::new();
    cli(&mut net, r, &mut s, "enable\nconf t\nint g0/0\nno shut\nint g0/0.1\nencapsulation dot1Q 1\nip address 192.168.1.1 255.255.255.0");
    set_ip(&mut net, pc, 0, "192.168.1.10/24");
    net.ping(pc, ip("192.168.1.1")).unwrap();
    net.run_until_idle(200);
    assert!(matches!(last_ping(&net), PingStatus::Success { .. }), "{:?}", last_ping(&net));
}

// ----------------------------------------------------------------------
// CLI: errori con il segno ^, suggerimenti, help contestuale, Tab, filtri
// ----------------------------------------------------------------------

#[test]
fn cli_error_caret_and_hints() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    // In modalità utente access-list non esiste: ^ sotto la parola e indicazione su come arrivarci.
    let out = s.execute(&mut net, r, "access-list 110");
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("        ^"), "{out}");
    assert_eq!(lines.next(), Some("% Invalid input detected at '^' marker."), "{out}");
    assert!(out.contains("enable") && out.contains("configure terminal"), "{out}");
    assert!(s.execute(&mut net, r, "acl 110").contains("access-list"));
    assert!(s.execute(&mut net, r, "conf t").contains("enable"));
    let help = s.execute(&mut net, r, "help");
    assert!(help.contains("Comandi disponibili") && help.contains("enable"), "{help}");

    cli(&mut net, r, &mut s, "enable\nconf t");
    // Manca il protocollo: il ^ va sotto l'indirizzo, con un esempio corretto.
    let line = "access-list 110 deny 192.168.1.2 255.255.255.0 host 192.168.2.2";
    let out = s.execute(&mut net, r, line);
    let col = out.lines().next().unwrap().find('^').unwrap();
    assert_eq!(col, "Router0(config)#".len() + line.find("192.168.1.2").unwrap(), "{out}");
    assert!(out.contains("protocollo"), "{out}");
    assert!(!net.devices[&r].acls.contains_key("110"));
    // Subnet mask al posto della wildcard: la regola si salva, con un avviso che non è un errore.
    let out = s.execute(&mut net, r, "access-list 110 deny ip 192.168.1.0 255.255.255.0 host 192.168.2.2");
    assert!(out.contains("0.0.0.255") && !crate::cli::is_error(&out), "{out}");
    assert_eq!(net.devices[&r].acls["110"].rules.len(), 1);
    // ACL standard con la destinazione: spiega che serve un'estesa.
    assert!(s.execute(&mut net, r, "access-list 10 permit 10.0.0.0 0.255.255.255 any").contains("estesa"));
    // show in configurazione: suggerisce do.
    assert!(s.execute(&mut net, r, "show run").contains("do show"));
    // ip access-group fuori dall'interfaccia.
    assert!(s.execute(&mut net, r, "ip access-group 110 in").contains("interface"));
    // ACL applicata ma non ancora creata: avviso, ma il comando è accettato.
    let out = cli(&mut net, r, &mut s, "int g0/0\nip access-group 199 out");
    assert!(out.contains("199") && !crate::cli::is_error(&out), "{out}");
    assert_eq!(net.devices[&r].interfaces[0].acl_out.as_deref(), Some("199"));
    // I comandi globali funzionano ancora dall'interfaccia.
    assert!(s.execute(&mut net, r, "access-list 110 permit ip any any").is_empty());
    // Senza console (comandi dell'interfaccia grafica) niente ^.
    let mut g = CliSession::config_session();
    let out = g.execute(&mut net, r, "acl 1");
    assert!(crate::cli::is_error(&out) && !out.contains('^'), "{out}");
}

#[test]
fn cli_contextual_help_and_completion() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    assert_eq!(s.complete(&net, r, "en").as_deref(), Some("enable "));
    cli(&mut net, r, &mut s, "enable");
    assert_eq!(s.complete(&net, r, "conf").as_deref(), Some("configure "));
    assert_eq!(s.complete(&net, r, "sh ip int b").as_deref(), Some("sh ip int brief "));
    cli(&mut net, r, &mut s, "conf t");
    assert_eq!(s.complete(&net, r, "int g0/").as_deref(), Some("int GigabitEthernet0/"));
    assert_eq!(s.complete(&net, r, "access-list 110 de").as_deref(), Some("access-list 110 deny "));

    let h = s.execute(&mut net, r, "access-list ?");
    assert!(h.contains("<1-99>") && h.contains("<100-199>"), "{h}");
    let h = s.execute(&mut net, r, "access-list 110 ?");
    assert!(h.contains("deny") && h.contains("permit") && h.contains("remark"), "{h}");
    let h = s.execute(&mut net, r, "access-list 110 pe?");
    assert!(h.contains("permit") && !h.contains("deny"), "{h}");
    let h = s.execute(&mut net, r, "access-list 110 deny ?");
    assert!(h.contains("ip") && h.contains("tcp"), "{h}");
    let h = s.execute(&mut net, r, "access-list 110 deny ip 10.0.0.0 ?");
    assert!(h.contains("Wildcard"), "{h}");
    let h = s.execute(&mut net, r, "access-list 110 deny tcp any any eq ?");
    assert!(h.contains("www") && h.contains("<0-65535>"), "{h}");
    let h = s.execute(&mut net, r, "access-list 10 permit any ?");
    assert!(h.contains("<cr>"), "{h}");
    cli(&mut net, r, &mut s, "int g0/0");
    let h = s.execute(&mut net, r, "ip access-group 110 ?");
    assert!(h.contains("in") && h.contains("out"), "{h}");
    let h = s.execute(&mut net, r, "do show ip ?");
    assert!(h.contains("access-lists") && h.contains("route"), "{h}");
    assert!(s.execute(&mut net, r, "xyz ?").contains("Unrecognized"));
}

#[test]
fn cli_show_filters_and_new_show_commands() {
    let (mut net, _pc0, r, _pc1) = routed();
    let mut s = CliSession::new();
    let out = cli(&mut net, r, &mut s, "en\nconf t\naccess-list 101 deny icmp any any echo\naccess-list 101 permit ip any any\nint g0/0\nip access-group 101 in\nend");
    assert!(!crate::cli::is_error(&out), "{out}");
    let det = s.execute(&mut net, r, "show ip interface g0/0");
    assert!(det.contains("Inbound  access list is 101") && det.contains("Outgoing access list is not set"), "{det}");
    let inc = s.execute(&mut net, r, "show running-config | include access");
    assert!(inc.lines().all(|l| l.contains("access")) && inc.contains("ip access-group 101 in"), "{inc}");
    let one = s.execute(&mut net, r, "show running-config interface g0/0");
    assert!(one.contains("interface GigabitEthernet0/0") && !one.contains("GigabitEthernet0/1"), "{one}");
    assert!(s.execute(&mut net, r, "show access-lists 101").contains("Extended IP access list 101"));
    assert!(s.execute(&mut net, r, "show access-lists 5").is_empty());
    assert!(s.execute(&mut net, r, "show ip route connected").lines().all(|l| l.starts_with('C') || l.starts_with('L')));
    for c in ["show clock", "show flash", "show protocols", "show controllers", "show users", "show privilege", "write memory", "terminal length 0", "debug ip packet", "copy running-config startup-config"] {
        let out = s.execute(&mut net, r, c);
        assert!(!out.contains("Invalid"), "{c}: {out}");
    }
    let sw = net.add_device(DeviceKind::Switch, [0.0, 0.0]);
    let mut s2 = CliSession::new();
    cli(&mut net, sw, &mut s2, "en");
    for c in ["show interfaces status", "show interfaces switchport", "show spanning-tree", "show vtp status"] {
        let out = s2.execute(&mut net, sw, c);
        assert!(!out.contains("Invalid"), "{c}: {out}");
    }
}

#[test]
fn cli_accepts_common_packet_tracer_commands() {
    let mut net = Network::new();
    let r = net.add_device(DeviceKind::Router, [0.0, 0.0]);
    let mut s = CliSession::new();
    let out = cli(
        &mut net,
        r,
        &mut s,
        "en\nconf t\nservice password-encryption\nusername admin secret cisco\nip domain-name scuola.it\ncrypto key generate rsa\n\
         ip ssh version 2\nno ip domain-lookup\nlogging synchronous\nline vty 0 4\npassword cisco\nlogin local\ntransport input ssh\n\
         access-class 10 in\nexit\nint g0/0\nip proxy-arp\nduplex auto\nspeed auto\nmtu 1500\nexit\n\
         access-list 120 permit gre any any\naccess-list 120 permit tcp any host 10.0.0.1 eq ftp-data established\nend",
    );
    assert!(!out.contains('%'), "{out}");
    assert!(s.execute(&mut net, r, "show access-lists").contains("permit gre any any"));
}
