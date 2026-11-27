//! Genera le reti di esempio in `esempi/`.
//! Uso: cargo run -p npt-core --example crea_esempio

use npt_core::cli::CliSession;
use npt_core::device::DhcpPool;
use npt_core::{DeviceId, DeviceKind, Endpoint, Network};

fn ios(net: &mut Network, dev: DeviceId, cmds: &str) {
    let mut s = CliSession::new();
    for l in format!("enable\nconfigure terminal\n{cmds}\nend").lines() {
        let out = s.execute(net, dev, l);
        assert!(!out.starts_with('%'), "{l}: {out}");
    }
}

fn host(net: &mut Network, d: DeviceId, ip: &str, gw: &str) {
    let dev = net.device_mut(d).unwrap();
    dev.interfaces[0].ip = Some(ip.parse().unwrap());
    dev.gateway = Some(gw.parse().unwrap());
}

fn save(net: &mut Network, name: &str) {
    net.reset_runtime();
    let path = format!("{}/../esempi/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&path, net.to_json().unwrap()).unwrap();
    println!("Scritto {path}");
}

fn due_lan() {
    let mut net = Network::new();
    let r0 = net.add_device(DeviceKind::Router, [480.0, 120.0]);
    let sw0 = net.add_device(DeviceKind::Switch, [260.0, 280.0]);
    let sw1 = net.add_device(DeviceKind::Switch, [700.0, 280.0]);
    let pcs: Vec<_> = [[140.0, 450.0], [300.0, 450.0], [620.0, 450.0]].into_iter().map(|p| net.add_device(DeviceKind::Pc, p)).collect();
    let srv = net.add_device(DeviceKind::Server, [800.0, 450.0]);
    let ep = |device, iface| Endpoint { device, iface };
    net.connect(ep(r0, 0), ep(sw0, 24)).unwrap();
    net.connect(ep(r0, 1), ep(sw1, 24)).unwrap();
    net.connect(ep(pcs[0], 0), ep(sw0, 0)).unwrap();
    net.connect(ep(pcs[1], 0), ep(sw0, 1)).unwrap();
    net.connect(ep(pcs[2], 0), ep(sw1, 0)).unwrap();
    net.connect(ep(srv, 0), ep(sw1, 1)).unwrap();
    ios(&mut net, r0, "int g0/0\nip address 192.168.1.1 255.255.255.0\nno shutdown\nint g0/1\nip address 192.168.2.1 255.255.255.0\nno shutdown");
    host(&mut net, pcs[0], "192.168.1.10/24", "192.168.1.1");
    host(&mut net, pcs[1], "192.168.1.11/24", "192.168.1.1");
    host(&mut net, pcs[2], "192.168.2.10/24", "192.168.2.1");
    host(&mut net, srv, "192.168.2.100/24", "192.168.2.1");
    save(&mut net, "due-lan-un-router.npt");
}

fn rip() {
    let mut net = Network::new();
    let r: Vec<_> = [[200.0, 160.0], [480.0, 80.0], [760.0, 160.0]].into_iter().map(|p| net.add_device(DeviceKind::Router, p)).collect();
    let pc0 = net.add_device(DeviceKind::Pc, [200.0, 380.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [760.0, 380.0]);
    net.connect_auto(r[0], r[1]).unwrap();
    net.connect_auto(r[1], r[2]).unwrap();
    net.connect_auto(pc0, r[0]).unwrap();
    net.connect_auto(pc1, r[2]).unwrap();
    ios(&mut net, r[0], "int g0/0\nip address 192.168.1.1 255.255.255.0\nno shutdown\nint s0/0/0\nip address 10.0.0.1 255.255.255.252\nclock rate 64000\nno shutdown\nrouter rip\nversion 2\nno auto-summary\nnetwork 192.168.1.0\nnetwork 10.0.0.0");
    ios(&mut net, r[1], "int s0/0/0\nip address 10.0.0.2 255.255.255.252\nno shutdown\nint s0/0/1\nip address 10.0.0.5 255.255.255.252\nclock rate 64000\nno shutdown\nrouter rip\nversion 2\nno auto-summary\nnetwork 10.0.0.0");
    ios(&mut net, r[2], "int s0/0/0\nip address 10.0.0.6 255.255.255.252\nno shutdown\nint g0/0\nip address 192.168.3.1 255.255.255.0\nno shutdown\nrouter rip\nversion 2\nno auto-summary\nnetwork 10.0.0.0\nnetwork 192.168.3.0");
    host(&mut net, pc0, "192.168.1.10/24", "192.168.1.1");
    host(&mut net, pc1, "192.168.3.10/24", "192.168.3.1");
    net.notes.push(npt_core::sim::Note { pos: [380.0, 300.0], text: "Le dorsali tra router sono cavi seriali (rossi).\nI router imparano le reti con RIP v2:\nprova 'show ip route' sulla CLI di Router0.".into() });
    save(&mut net, "rip-tre-router.npt");
}

fn nat() {
    let mut net = Network::new();
    let pcs: Vec<_> = [[120.0, 420.0], [300.0, 420.0]].into_iter().map(|p| net.add_device(DeviceKind::Pc, p)).collect();
    let sw = net.add_device(DeviceKind::Switch, [210.0, 260.0]);
    let r0 = net.add_device(DeviceKind::Router, [420.0, 140.0]);
    let isp = net.add_device(DeviceKind::Router, [700.0, 140.0]);
    let srv = net.add_device(DeviceKind::Server, [700.0, 380.0]);
    for pc in &pcs {
        net.connect_auto(*pc, sw).unwrap();
    }
    net.connect_auto(sw, r0).unwrap();
    net.connect_auto(r0, isp).unwrap();
    net.connect_auto(srv, isp).unwrap();
    net.device_mut(r0).unwrap().name = "Casa".into();
    net.device_mut(isp).unwrap().name = "ISP".into();
    ios(&mut net, isp, "int s0/0/0\nip address 200.0.0.2 255.255.255.252\nno shutdown\nint g0/0\nip address 8.8.8.1 255.255.255.0\nno shutdown");
    ios(&mut net, r0, "int g0/0\nip address 192.168.1.1 255.255.255.0\nip nat inside\nno shutdown\nint s0/0/0\nip address 200.0.0.1 255.255.255.252\nip nat outside\nclock rate 64000\nno shutdown\nexit\nip route 0.0.0.0 0.0.0.0 200.0.0.2\naccess-list 1 permit 192.168.1.0 0.0.0.255\nip nat inside source list 1 interface s0/0/0 overload");
    host(&mut net, pcs[0], "192.168.1.10/24", "192.168.1.1");
    host(&mut net, pcs[1], "192.168.1.11/24", "192.168.1.1");
    host(&mut net, srv, "8.8.8.8/24", "8.8.8.1");
    net.notes.push(npt_core::sim::Note { pos: [420.0, 280.0], text: "Il router Casa traduce gli indirizzi privati\nnel suo IP pubblico (PAT).\nPing da PC0 a 8.8.8.8, poi 'show ip nat translations'.".into() });
    save(&mut net, "nat-pat.npt");
}

fn wifi() {
    let mut net = Network::new();
    let r0 = net.add_device(DeviceKind::Router, [180.0, 140.0]);
    let sw = net.add_device(DeviceKind::Switch, [380.0, 140.0]);
    let ap = net.add_device(DeviceKind::AccessPoint, [600.0, 220.0]);
    let srv = net.add_device(DeviceKind::Server, [380.0, 360.0]);
    let laptop = net.add_device(DeviceKind::Laptop, [780.0, 120.0]);
    let phone = net.add_device(DeviceKind::Smartphone, [760.0, 380.0]);
    let _ = phone;
    net.connect_auto(r0, sw).unwrap();
    net.connect_auto(ap, sw).unwrap();
    net.connect_auto(srv, sw).unwrap();
    ios(&mut net, r0, "int g0/0\nip address 192.168.10.1 255.255.255.0\nno shutdown");
    host(&mut net, srv, "192.168.10.2/24", "192.168.10.1");
    {
        let d = net.device_mut(srv).unwrap();
        d.services.dhcp = true;
        let mut p = DhcpPool::new("wifi");
        p.network = Some("192.168.10.0/24".parse().unwrap());
        p.start = Some("192.168.10.100".parse().unwrap());
        p.default_router = Some("192.168.10.1".parse().unwrap());
        p.max_users = Some(50);
        d.dhcp_pools.push(p);
    }
    for d in [ap, laptop, phone] {
        let w = &mut net.device_mut(d).unwrap().wifi;
        w.ssid = "Scuola".into();
        w.security = npt_core::device::WifiSecurity::Wpa2Psk;
        w.key = "rete2026".into();
    }
    let wl = net.device(laptop).unwrap().wireless_iface().unwrap();
    net.device_mut(laptop).unwrap().interfaces[wl].dhcp_client = true;
    net.notes.push(npt_core::sim::Note { pos: [560.0, 470.0], text: "SSID \"Scuola\", WPA2, password rete2026.\nLaptop e smartphone ricevono l'indirizzo dal DHCP del server.\nSposta lo smartphone fuori dal cerchio: perde il Wi-Fi.".into() });
    save(&mut net, "wifi.npt");
}

fn ipv6() {
    let mut net = Network::new();
    let r0 = net.add_device(DeviceKind::Router, [440.0, 120.0]);
    let sw0 = net.add_device(DeviceKind::Switch, [240.0, 260.0]);
    let sw1 = net.add_device(DeviceKind::Switch, [640.0, 260.0]);
    let pc0 = net.add_device(DeviceKind::Pc, [160.0, 420.0]);
    let pc1 = net.add_device(DeviceKind::Pc, [320.0, 420.0]);
    let pc2 = net.add_device(DeviceKind::Pc, [640.0, 420.0]);
    net.connect_auto(r0, sw0).unwrap();
    net.connect_auto(r0, sw1).unwrap();
    for (pc, sw) in [(pc0, sw0), (pc1, sw0), (pc2, sw1)] {
        net.connect_auto(pc, sw).unwrap();
    }
    ios(&mut net, r0, "ipv6 unicast-routing\nint g0/0\nipv6 address 2001:db8:1::1/64\nno shutdown\nint g0/1\nipv6 address 2001:db8:2::1/64\nno shutdown");
    {
        let d = net.device_mut(pc0).unwrap();
        d.interfaces[0].ipv6.push("2001:db8:1::10/64".parse().unwrap());
        d.ipv6_gateway = Some("2001:db8:1::1".parse().unwrap());
    }
    for pc in [pc1, pc2] {
        net.ipv6_autoconfig(pc, 0);
    }
    net.run_until_idle(500);
    net.notes.push(npt_core::sim::Note { pos: [700.0, 100.0], text: "PC0 ha un indirizzo IPv6 statico,\nPC1 e PC2 lo ottengono da soli (SLAAC).\nProva: ping 2001:db8:1::10 dal prompt di PC2.".into() });
    save(&mut net, "ipv6.npt");
}

fn main() {
    due_lan();
    rip();
    nat();
    wifi();
    ipv6();
}
