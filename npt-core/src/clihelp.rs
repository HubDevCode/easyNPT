//! Help contestuale (`?`) e completamento con Tab della CLI IOS.
//!
//! Per ogni modalità c'è l'elenco dei comandi e, per i comandi più usati, le parole
//! che possono seguire (come l'albero dei comandi di Packet Tracer): `access-list ?`,
//! `access-list 110 deny ?`, `ip access-group ?`, `show ip ?`, …

use crate::acl::{numbered_kind, ICMP_TYPES, OTHER_PROTOCOLS, PORT_NAMES};
use crate::cli::CliMode;
use crate::device::{expand_iface_name, DeviceId, DeviceKind};
use crate::sim::Network;
use std::net::Ipv4Addr;

/// (parola, descrizione)
pub(crate) type Opt = (String, String);

const CR: &str = "<cr>";

fn o(list: &[(&str, &str)]) -> Vec<Opt> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn cr() -> Vec<Opt> {
    o(&[(CR, "")])
}

/// Segnaposto come `A.B.C.D`, `WORD`, `<1-99>`: si mostrano nell'help ma non si completano.
pub(crate) fn is_placeholder(w: &str) -> bool {
    w.starts_with('<') || w.contains('<') || (w.chars().any(|c| c.is_ascii_uppercase()) && !w.chars().any(|c| c.is_ascii_lowercase()))
}

/// Parola chiave che inizia con `tok` (esatta o abbreviazione univoca).
fn resolve<'a>(tok: &str, options: &[&'a str]) -> Option<&'a str> {
    let t = tok.to_ascii_lowercase();
    if let Some(x) = options.iter().find(|o| **o == t) {
        return Some(x);
    }
    let m: Vec<&&str> = options.iter().filter(|o| o.starts_with(&t)).collect();
    if m.len() == 1 { Some(m[0]) } else { None }
}

fn keys(list: &[Opt]) -> Vec<&str> {
    list.iter().map(|(k, _)| k.as_str()).collect()
}

/// Specifica "lineare": dopo n argomenti si mostrano le opzioni `specs[n]`, poi `<cr>`.
fn linear(rest: &[&str], specs: &[&[(&str, &str)]]) -> Vec<Opt> {
    match specs.get(rest.len()) {
        Some(s) => o(s),
        None => cr(),
    }
}

// ----------------------------------------------------------------------
// Comandi di primo livello
// ----------------------------------------------------------------------

pub(crate) fn commands(mode: &CliMode, kind: DeviceKind) -> Vec<Opt> {
    let l2 = kind.is_l2();
    let mut v: Vec<(&str, &str)> = match mode {
        CliMode::User => vec![
            ("enable", "Entra in modalità privilegiata (prompt #)"),
            ("exit", "Chiude la sessione"),
            ("help", "Spiega come usare l'help"),
            ("logout", "Chiude la sessione"),
            ("ping", "Invia messaggi ICMP echo"),
            ("show", "Mostra informazioni sul dispositivo"),
            ("ssh", "Apre una connessione SSH (non simulata)"),
            ("telnet", "Apre una connessione Telnet (non simulata)"),
            ("terminal", "Imposta i parametri del terminale"),
            ("traceroute", "Mostra il percorso verso una destinazione"),
        ],
        CliMode::Enable => vec![
            ("clear", "Azzera tabelle e contatori (arp-cache, mac address-table, access-list counters, ip nat)"),
            ("clock", "Imposta l'orologio (clock set)"),
            ("configure", "Entra in modalità di configurazione (configure terminal)"),
            ("copy", "Salva la configurazione (copy running-config startup-config)"),
            ("debug", "Debug (non simulato: usa la modalità Simulazione)"),
            ("dir", "Elenca i file della memoria flash"),
            ("disable", "Torna alla modalità utente (prompt >)"),
            ("enable", "Resta in modalità privilegiata"),
            ("erase", "Cancella la configurazione di avvio"),
            ("exit", "Esce dalla modalità privilegiata"),
            ("help", "Spiega come usare l'help"),
            ("logout", "Chiude la sessione"),
            ("no", "Disattiva un debug"),
            ("ping", "Invia messaggi ICMP echo"),
            ("reload", "Riavvia il dispositivo"),
            ("setup", "Configurazione guidata (non disponibile)"),
            ("show", "Mostra informazioni sul dispositivo"),
            ("ssh", "Apre una connessione SSH (non simulata)"),
            ("telnet", "Apre una connessione Telnet (non simulata)"),
            ("terminal", "Imposta i parametri del terminale"),
            ("traceroute", "Mostra il percorso verso una destinazione"),
            ("undebug", "Disattiva il debug"),
            ("write", "Salva la configurazione (write memory)"),
        ],
        CliMode::Config => {
            let mut v = vec![
                ("aaa", "Autenticazione AAA (accettato, non simulato)"),
                ("banner", "Messaggio di benvenuto (banner motd #testo#)"),
                ("boot", "Immagine di avvio (accettato, non simulato)"),
                ("cdp", "Cisco Discovery Protocol (accettato)"),
                ("clock", "Fuso orario (accettato)"),
                ("crypto", "Chiavi e crittografia (accettato, non simulato)"),
                ("do", "Esegue un comando della modalità privilegiata (do show run)"),
                ("enable", "Password della modalità privilegiata (enable secret)"),
                ("end", "Torna alla modalità privilegiata"),
                ("exit", "Esce dalla modalità di configurazione"),
                ("help", "Spiega come usare l'help"),
                ("hostname", "Imposta il nome del dispositivo"),
                ("interface", "Configura un'interfaccia (anche interface range)"),
                ("ip", "Comandi IP globali (route, dhcp, nat, access-list, …)"),
                ("ipv6", "ipv6 unicast-routing | ipv6 route"),
                ("line", "Configura console e terminali virtuali (line console 0, line vty 0 4)"),
                ("logging", "Registrazione dei messaggi (accettato)"),
                ("login", "Opzioni di accesso (accettato)"),
                ("no", "Annulla un comando"),
                ("ntp", "Sincronizzazione dell'orologio (accettato)"),
                ("security", "Requisiti delle password (accettato)"),
                ("service", "Servizi (service password-encryption, accettato)"),
                ("snmp-server", "SNMP (accettato, non simulato)"),
                ("spanning-tree", "Spanning Tree (accettato: è automatico)"),
                ("username", "Utenti locali (accettato)"),
            ];
            if l2 {
                v.push(("mac-address-table", "Voci statiche della tabella MAC (accettato)"));
                v.push(("vlan", "Crea una VLAN ed entra nella sua configurazione"));
                v.push(("vtp", "VLAN Trunking Protocol (accettato, non simulato)"));
            } else {
                v.push(("access-list", "ACL numerata: access-list 110 deny ip ORIGINE DESTINAZIONE"));
                v.push(("router", "Routing dinamico: router rip"));
            }
            v
        }
        CliMode::Iface(_) => {
            let mut v = vec![
                ("bandwidth", "Banda dell'interfaccia (accettato)"),
                ("cdp", "CDP sull'interfaccia (accettato)"),
                ("delay", "Ritardo (accettato)"),
                ("description", "Descrizione dell'interfaccia"),
                ("duplex", "Duplex (accettato)"),
                ("exit", "Torna alla configurazione globale"),
                ("help", "Spiega come usare l'help"),
                ("ip", "Indirizzo IP, ACL (ip access-group), NAT, helper-address"),
                ("ipv6", "Indirizzi IPv6"),
                ("mac-address", "Indirizzo MAC (accettato)"),
                ("mtu", "MTU (accettato)"),
                ("no", "Annulla un comando (no shutdown accende la porta)"),
                ("shutdown", "Spegne l'interfaccia"),
                ("speed", "Velocità (accettato)"),
            ];
            if l2 {
                v.push(("channel-group", "EtherChannel (accettato, non simulato)"));
                v.push(("spanning-tree", "portfast, bpduguard (accettato)"));
                v.push(("storm-control", "Controllo dei broadcast (accettato)"));
                v.push(("switchport", "mode access|trunk, access vlan N, trunk native|allowed vlan"));
            } else {
                v.push(("clock", "clock rate <bps> (interfacce seriali)"));
                v.push(("encapsulation", "dot1Q <vlan> [native] (sottointerfacce) | hdlc | ppp (seriali)"));
                v.push(("keepalive", "Keepalive (accettato)"));
                v.push(("standby", "HSRP (accettato, non simulato)"));
            }
            v
        }
        CliMode::Router => vec![
            ("auto-summary", "Riassume le reti ai confini classful (no auto-summary per disattivare)"),
            ("default-information", "default-information originate: annuncia la rotta di default"),
            ("distance", "Distanza amministrativa (accettato)"),
            ("exit", "Torna alla configurazione globale"),
            ("maximum-paths", "Percorsi di uguale costo (accettato)"),
            ("network", "Attiva RIP sulle interfacce della rete classful (network 10.0.0.0)"),
            ("no", "Annulla un comando"),
            ("passive-interface", "Non invia aggiornamenti su un'interfaccia"),
            ("redistribute", "redistribute static|connected"),
            ("timers", "Timer di RIP (accettato)"),
            ("version", "Versione di RIP (1 o 2)"),
        ],
        CliMode::Acl { extended, .. } => {
            let (d, p) = if *extended {
                ("deny <protocollo> <origine> <destinazione>: blocca", "permit <protocollo> <origine> <destinazione>: lascia passare")
            } else {
                ("deny <origine>: blocca (origine: any | host A.B.C.D | A.B.C.D wildcard)", "permit <origine>: lascia passare")
            };
            vec![
                ("<1-2147483647>", "Numero di sequenza della regola (es. 15 deny …)"),
                ("deny", d),
                ("exit", "Torna alla configurazione globale"),
                ("no", "no <seq> elimina una regola"),
                ("permit", p),
                ("remark", "Commento"),
            ]
        }
        CliMode::Vlan(_) => vec![
            ("exit", "Torna alla configurazione globale"),
            ("name", "Nome della VLAN"),
            ("no", "Annulla un comando"),
        ],
        CliMode::DhcpPool(_) => vec![
            ("default-router", "Gateway assegnato ai client"),
            ("dns-server", "Server DNS assegnato ai client"),
            ("domain-name", "Dominio (accettato)"),
            ("exit", "Torna alla configurazione globale"),
            ("lease", "Durata del lease (accettato)"),
            ("network", "Rete del pool (network 192.168.1.0 255.255.255.0)"),
            ("no", "Annulla un comando"),
            ("option", "Opzioni DHCP (accettato)"),
        ],
        CliMode::Line => vec![
            ("access-class", "ACL per l'accesso remoto (accettato)"),
            ("exec-timeout", "Disconnessione per inattività (accettato)"),
            ("exit", "Torna alla configurazione globale"),
            ("history", "Comandi ricordati (accettato)"),
            ("logging", "logging synchronous (accettato)"),
            ("login", "Richiede la password (login, login local)"),
            ("no", "Annulla un comando"),
            ("password", "Password della linea"),
            ("privilege", "Livello di privilegio (accettato)"),
            ("transport", "transport input ssh|telnet|all|none (accettato)"),
        ],
        CliMode::EnablePassword => vec![],
    };
    v.sort_by_key(|(k, _)| (!k.starts_with('<'), *k));
    o(&v)
}

// ----------------------------------------------------------------------
// Parole successive
// ----------------------------------------------------------------------

/// Possibili parole dopo `w` (parole già complete) nella modalità data.
pub(crate) fn next_words(mode: &CliMode, net: &Network, dev: DeviceId, w: &[&str]) -> Vec<Opt> {
    let kind = net.devices[&dev].kind;
    let exec = matches!(mode, CliMode::User | CliMode::Enable);
    let first = w[0].to_ascii_lowercase();
    if !exec && first.len() >= 2 && "do".starts_with(&first) {
        return if w.len() == 1 { commands(&CliMode::Enable, kind) } else { exec_next(&CliMode::Enable, net, dev, &w[1..]) };
    }
    if !exec && first.len() >= 2 && "no".starts_with(&first) && !matches!(mode, CliMode::Acl { .. }) {
        if w.len() == 1 {
            let mut v = commands(mode, kind);
            v.retain(|(k, _)| !matches!(k.as_str(), "do" | "end" | "exit" | "help" | "no"));
            if !matches!(mode, CliMode::Config) {
                v.extend(commands(&CliMode::Config, kind).into_iter().filter(|(k, _)| !matches!(k.as_str(), "do" | "end" | "exit" | "help" | "no")));
            }
            return v;
        }
        return next_words(mode, net, dev, &w[1..]);
    }
    let sub = match mode {
        CliMode::User | CliMode::Enable => return exec_next(mode, net, dev, w),
        CliMode::Config => return config_next(net, dev, w),
        CliMode::Iface(ifs) => iface_next(net, dev, ifs, w),
        CliMode::Router => router_next(net, dev, w),
        CliMode::Acl { extended, .. } => acl_mode_next(*extended, w),
        CliMode::Vlan(_) => resolve(w[0], &["name"]).map(|_| linear(&w[1..], &[&[("WORD", "Nome della VLAN (fino a 32 caratteri)")]])),
        CliMode::DhcpPool(_) => dhcp_next(w),
        CliMode::Line => line_next(net, dev, w),
        CliMode::EnablePassword => return vec![],
    };
    // Come su IOS, nelle sottomodalità valgono anche i comandi globali.
    sub.unwrap_or_else(|| config_next(net, dev, w))
}

fn iface_names(net: &Network, dev: DeviceId) -> Vec<Opt> {
    net.devices[&dev].interfaces.iter().map(|i| (i.name.clone(), "Interfaccia".to_string())).collect()
}

fn acl_names(net: &Network, dev: DeviceId, ext: Option<bool>) -> Vec<Opt> {
    net.devices[&dev]
        .acls
        .iter()
        .filter(|(_, a)| ext.is_none_or(|e| a.extended == e))
        .map(|(n, a)| (n.clone(), format!("ACL {} esistente", if a.extended { "estesa" } else { "standard" })))
        .collect()
}

fn exec_next(mode: &CliMode, net: &Network, dev: DeviceId, w: &[&str]) -> Vec<Opt> {
    let kind = net.devices[&dev].kind;
    let cmds = commands(mode, kind);
    let Some(cmd) = resolve(w[0], &keys(&cmds)) else { return vec![] };
    let rest = &w[1..];
    match cmd {
        "show" => show_next(net, dev, rest),
        "ping" | "traceroute" | "telnet" | "ssh" => linear(rest, &[&[("WORD", "Indirizzo IP o nome della destinazione")]]),
        "configure" => linear(rest, &[&[("terminal", "Configurazione da terminale")]]),
        "copy" => linear(
            rest,
            &[
                &[("running-config", "Configurazione in uso"), ("startup-config", "Configurazione di avvio")],
                &[("startup-config", "Configurazione di avvio"), ("running-config", "Configurazione in uso")],
            ],
        ),
        "write" => linear(rest, &[&[("erase", "Cancella la configurazione di avvio"), ("memory", "Salva la configurazione"), ("terminal", "Mostra la configurazione"), (CR, "")]]),
        "erase" => linear(rest, &[&[("startup-config", "Configurazione di avvio")]]),
        "clock" => linear(rest, &[&[("set", "Imposta data e ora")], &[("HH:MM:SS", "Ora")], &[("<1-31>", "Giorno")], &[("MONTH", "Mese")], &[("<1993-2035>", "Anno")]]),
        "terminal" => match rest.len() {
            0 => o(&[("length", "Righe per pagina"), ("monitor", "Mostra i messaggi di log"), ("no", "Annulla"), ("width", "Colonne")]),
            1 if resolve(rest[0], &["length", "width"]).is_some() => o(&[("<0-512>", "Numero (0 = senza pausa)")]),
            _ => cr(),
        },
        "debug" | "undebug" => linear(rest, &[&[("all", "Tutti i debug"), ("ip", "Debug IP")]]),
        "no" => linear(rest, &[&[("debug", "Disattiva un debug")]]),
        "clear" => match rest.len() {
            0 => o(&[
                ("access-list", "Contatori delle ACL"),
                ("arp-cache", "Cache ARP"),
                ("ip", "Tabelle IP (nat, route, arp)"),
                ("mac-address-table", "Tabella MAC"),
            ]),
            _ => match resolve(rest[0], &["access-list", "arp-cache", "ip", "mac-address-table", "mac"]) {
                Some("access-list") => linear(&rest[1..], &[&[("counters", "Azzera i contatori")]]),
                Some("ip") => match rest.get(1).and_then(|x| resolve(x, &["nat", "route", "arp"])) {
                    None if rest.len() == 1 => o(&[("arp", "Cache ARP"), ("nat", "Traduzioni NAT"), ("route", "Rotte apprese")]),
                    Some("nat") => linear(&rest[2..], &[&[("translation", "Traduzioni")], &[("*", "Tutte")]]),
                    Some("route") => linear(&rest[2..], &[&[("*", "Tutte le rotte")]]),
                    _ => cr(),
                },
                Some("mac") => linear(&rest[1..], &[&[("address-table", "Tabella MAC")]]),
                _ => cr(),
            },
        },
        _ => cr(),
    }
}

fn show_next(net: &Network, dev: DeviceId, rest: &[&str]) -> Vec<Opt> {
    let kind = net.devices[&dev].kind;
    let l2 = kind.is_l2();
    if let Some(p) = rest.iter().position(|x| *x == "|") {
        return linear(
            &rest[p + 1..],
            &[
                &[("begin", "Dalla prima riga che contiene il testo"), ("exclude", "Righe che non contengono il testo"), ("include", "Righe che contengono il testo"), ("section", "Sezioni che contengono il testo")],
                &[("LINE", "Testo da cercare")],
            ],
        );
    }
    let mut top = vec![
        ("access-lists", "Elenco delle ACL con i contatori"),
        ("arp", "Tabella ARP"),
        ("cdp", "Vicini collegati (cdp neighbors)"),
        ("clock", "Orologio"),
        ("controllers", "Controller delle interfacce"),
        ("flash:", "File della memoria flash"),
        ("history", "Comandi digitati"),
        ("hosts", "Server DNS e nomi"),
        ("interfaces", "Stato e dettagli delle interfacce"),
        ("ip", "Informazioni IP (interface brief, route, …)"),
        ("ipv6", "Informazioni IPv6"),
        ("privilege", "Livello di privilegio"),
        ("protocols", "Protocolli attivi sulle interfacce"),
        ("running-config", "Configurazione in uso"),
        ("sessions", "Connessioni aperte"),
        ("startup-config", "Configurazione di avvio"),
        ("terminal", "Parametri del terminale"),
        ("users", "Sessioni aperte"),
        ("version", "Versione e hardware"),
    ];
    if l2 {
        top.push(("mac-address-table", "Tabella MAC"));
        top.push(("spanning-tree", "Stato delle porte nello Spanning Tree"));
        top.push(("vlan", "VLAN e porte"));
        top.push(("vtp", "VTP"));
    }
    top.sort();
    if rest.is_empty() {
        return o(&top);
    }
    let names: Vec<&str> = top.iter().map(|(k, _)| *k).collect();
    let with_pipe = |mut v: Vec<Opt>| {
        if v.iter().any(|(k, _)| k == CR) {
            v.insert(v.len() - 1, ("|".into(), "Filtra l'output (include, exclude, begin, section)".into()));
        }
        v
    };
    let r = &rest[1..];
    let out = match resolve(rest[0], &names).or_else(|| resolve(rest[0], &["mac"])) {
        None => return vec![],
        Some("ip") => match r.first().map(|x| resolve(x, &["access-lists", "arp", "dhcp", "interface", "nat", "protocols", "rip", "route", "ssh"])) {
            None => o(&[
                ("access-lists", "ACL con i contatori"),
                ("arp", "Tabella ARP"),
                ("dhcp", "DHCP (binding, pool)"),
                ("interface", "Interfacce (brief = riassunto)"),
                ("nat", "NAT (translations, statistics)"),
                ("protocols", "Protocolli di routing"),
                ("rip", "Database RIP"),
                ("route", "Tabella di routing"),
                ("ssh", "Stato di SSH"),
            ]),
            Some(None) => return vec![],
            Some(Some(sub)) => {
                let r2 = &r[1..];
                match sub {
                    "interface" if r2.is_empty() => {
                        let mut v = o(&[("brief", "Riassunto: IP e stato di ogni interfaccia")]);
                        v.extend(iface_names(net, dev));
                        v.push((CR.into(), String::new()));
                        v
                    }
                    "nat" => linear(r2, &[&[("statistics", "Statistiche"), ("translations", "Traduzioni attive")]]),
                    "dhcp" => linear(r2, &[&[("binding", "Indirizzi assegnati"), ("pool", "Pool configurati")]]),
                    "rip" => linear(r2, &[&[("database", "Rotte RIP")]]),
                    "route" => linear(r2, &[&[("connected", "Solo le reti connesse"), ("rip", "Solo le rotte RIP"), ("static", "Solo le rotte statiche"), (CR, "")]]),
                    "access-lists" if r2.is_empty() => {
                        let mut v = o(&[("<1-199>", "Numero dell'ACL"), ("WORD", "Nome dell'ACL")]);
                        v.extend(acl_names(net, dev, None));
                        v.push((CR.into(), String::new()));
                        v
                    }
                    _ => cr(),
                }
            }
        },
        Some("ipv6") => match r.len() {
            0 => o(&[("interface", "Interfacce IPv6"), ("neighbors", "Vicini IPv6"), ("route", "Tabella di routing IPv6")]),
            1 if resolve(r[0], &["interface"]).is_some() => o(&[("brief", "Riassunto")]),
            _ => cr(),
        },
        Some("interfaces") if r.is_empty() => {
            let mut v = iface_names(net, dev);
            if l2 {
                v.extend(o(&[("status", "Stato delle porte"), ("switchport", "Modalità delle porte"), ("trunk", "Porte trunk")]));
            }
            v.push((CR.into(), String::new()));
            v
        }
        Some("access-lists") if r.is_empty() => {
            let mut v = o(&[("<1-199>", "Numero dell'ACL"), ("WORD", "Nome dell'ACL")]);
            v.extend(acl_names(net, dev, None));
            v.push((CR.into(), String::new()));
            v
        }
        Some("running-config") => match r.len() {
            0 => o(&[("interface", "Solo la configurazione di un'interfaccia"), (CR, "")]),
            1 if resolve(r[0], &["interface"]).is_some() => iface_names(net, dev),
            _ => cr(),
        },
        Some("cdp") => linear(r, &[&[("neighbors", "Vicini collegati")], &[("detail", "Dettagli"), (CR, "")]]),
        Some("vlan") => linear(r, &[&[("brief", "Riassunto"), (CR, "")]]),
        Some("mac") => linear(r, &[&[("address-table", "Tabella MAC")]]),
        Some("vtp") => linear(r, &[&[("status", "Stato di VTP")]]),
        _ => cr(),
    };
    with_pipe(out)
}

fn config_next(net: &Network, dev: DeviceId, w: &[&str]) -> Vec<Opt> {
    let kind = net.devices[&dev].kind;
    let cmds = commands(&CliMode::Config, kind);
    let Some(cmd) = resolve(w[0], &keys(&cmds)) else { return vec![] };
    let rest = &w[1..];
    match cmd {
        "hostname" => linear(rest, &[&[("WORD", "Nome del dispositivo")]]),
        "interface" => match rest.first() {
            None => {
                let mut v = iface_names(net, dev);
                v.push(("range".into(), "Più interfacce insieme (interface range fa0/1 - 10)".into()));
                if kind == DeviceKind::Switch {
                    v.push(("Vlan".into(), "Interfaccia VLAN (interface vlan 1)".into()));
                }
                v
            }
            Some(x) if x.len() >= 2 && "range".starts_with(&x.to_ascii_lowercase()) => {
                if rest.len() == 1 { o(&[("WORD", "Elenco di porte, es. fa0/1 - 10, fa0/20")]) } else { cr() }
            }
            _ => cr(),
        },
        "ip" => ip_global_next(net, dev, rest),
        "access-list" => match rest.first() {
            None => o(&[
                ("<1-99>", "ACL IP standard (controlla solo l'origine)"),
                ("<100-199>", "ACL IP estesa (protocollo, origine, destinazione, porte)"),
                ("<1300-1999>", "ACL IP standard (intervallo esteso)"),
                ("<2000-2699>", "ACL IP estesa (intervallo esteso)"),
            ]),
            Some(n) => match numbered_kind(n) {
                Some(ext) => acl_rule_next(ext, &rest[1..]),
                None => vec![],
            },
        },
        "router" => linear(
            rest,
            &[&[
                ("bgp", "BGP (non disponibile)"),
                ("eigrp", "EIGRP (non disponibile)"),
                ("ospf", "OSPF (non disponibile)"),
                ("rip", "Routing Information Protocol"),
            ]],
        ),
        "enable" => linear(rest, &[&[("password", "Password in chiaro"), ("secret", "Password cifrata (consigliata)")], &[("LINE", "La password")]]),
        "banner" => linear(rest, &[&[("motd", "Messaggio del giorno")], &[("LINE", "c testo c, dove c è un carattere delimitatore (es. #Benvenuto#)")]]),
        "line" => match rest.len() {
            0 => o(&[("aux", "Porta ausiliaria"), ("console", "Porta console"), ("vty", "Terminali virtuali (telnet/ssh)")]),
            1 => match resolve(rest[0], &["console", "vty", "aux"]) {
                Some("vty") => o(&[("<0-15>", "Prima linea")]),
                Some(_) => o(&[("0", "Linea 0")]),
                None => vec![],
            },
            2 if resolve(rest[0], &["vty"]).is_some() => o(&[("<1-15>", "Ultima linea"), (CR, "")]),
            _ => cr(),
        },
        "vlan" => linear(rest, &[&[("<1-4094>", "Numero della VLAN (anche elenco: 10,20-30)")]]),
        "ipv6" => match rest.first().map(|x| resolve(x, &["unicast-routing", "route"])) {
            None => o(&[("route", "Rotta statica IPv6"), ("unicast-routing", "Attiva l'inoltro IPv6")]),
            Some(Some("route")) => match rest.len() {
                1 => o(&[("X:X:X:X::X/<0-128>", "Prefisso di destinazione (es. ::/0)")]),
                2 => {
                    let mut v = o(&[("X:X:X:X::X", "Next hop")]);
                    v.extend(iface_names(net, dev));
                    v
                }
                3 => o(&[("X:X:X:X::X", "Next hop (link-local, con l'interfaccia)"), (CR, "")]),
                _ => cr(),
            },
            _ => cr(),
        },
        "username" => linear(rest, &[&[("WORD", "Nome utente")], &[("password", "Password in chiaro"), ("privilege", "Livello"), ("secret", "Password cifrata")], &[("LINE", "La password")]]),
        "service" => linear(rest, &[&[("password-encryption", "Cifra le password"), ("timestamps", "Orario nei messaggi")]]),
        "spanning-tree" => linear(rest, &[&[("mode", "pvst | rapid-pvst"), ("portfast", "Portfast predefinito"), ("vlan", "Parametri per VLAN")]]),
        "cdp" => linear(rest, &[&[("run", "Attiva CDP")]]),
        _ => cr(),
    }
}

fn ip_global_next(net: &Network, dev: DeviceId, rest: &[&str]) -> Vec<Opt> {
    let kind = net.devices[&dev].kind;
    let router = kind.is_router();
    let mut top = vec![
        ("domain-lookup", "Risoluzione dei nomi (no ip domain-lookup)"),
        ("domain-name", "Dominio del dispositivo"),
        ("host", "Nome statico (accettato)"),
        ("http", "Server web (accettato)"),
        ("name-server", "Server DNS"),
        ("routing", "Routing IP (accettato)"),
        ("ssh", "Server SSH (accettato)"),
    ];
    if router {
        top.extend([
            ("access-list", "ACL con nome: ip access-list standard|extended NOME"),
            ("dhcp", "Server DHCP (pool, excluded-address)"),
            ("nat", "NAT (inside source, pool)"),
            ("route", "Rotta statica: ip route RETE MASCHERA NEXT-HOP"),
        ]);
    } else {
        top.push(("default-gateway", "Gateway per la gestione dello switch"));
    }
    top.sort();
    let Some(first) = rest.first() else { return o(&top) };
    let names: Vec<&str> = top.iter().map(|(k, _)| *k).collect();
    let r = &rest[1..];
    match resolve(first, &names) {
        None => vec![],
        Some("access-list") => match r.len() {
            0 => o(&[("extended", "ACL estesa"), ("standard", "ACL standard")]),
            1 => match resolve(r[0], &["standard", "extended"]) {
                Some("standard") => o(&[("<1-99>", "Numero dell'ACL standard"), ("WORD", "Nome dell'ACL")]),
                Some(_) => o(&[("<100-199>", "Numero dell'ACL estesa"), ("WORD", "Nome dell'ACL")]),
                None => vec![],
            },
            _ => cr(),
        },
        Some("route") => linear(
            r,
            &[
                &[("A.B.C.D", "Rete di destinazione (0.0.0.0 per la rotta di default)")],
                &[("A.B.C.D", "Subnet mask della destinazione (es. 255.255.255.0)")],
                &[("A.B.C.D", "Next hop: indirizzo del router successivo")],
            ],
        ),
        Some("default-gateway") | Some("name-server") => linear(r, &[&[("A.B.C.D", "Indirizzo IP")]]),
        Some("domain-name") | Some("host") => linear(r, &[&[("WORD", "Nome")]]),
        Some("dhcp") => match r.first().map(|x| resolve(x, &["pool", "excluded-address"])) {
            None => o(&[("excluded-address", "Indirizzi da non assegnare"), ("pool", "Crea un pool ed entra nella sua configurazione")]),
            Some(Some("pool")) => linear(&r[1..], &[&[("WORD", "Nome del pool")]]),
            Some(Some(_)) => linear(&r[1..], &[&[("A.B.C.D", "Primo indirizzo escluso")], &[("A.B.C.D", "Ultimo indirizzo escluso"), (CR, "")]]),
            _ => vec![],
        },
        Some("nat") => match r.first().map(|x| resolve(x, &["inside", "outside", "pool"])) {
            None => o(&[("inside", "Traduzione degli indirizzi interni"), ("outside", "Traduzione degli indirizzi esterni (non disponibile)"), ("pool", "Pool di indirizzi pubblici")]),
            Some(Some("pool")) => linear(
                &r[1..],
                &[
                    &[("WORD", "Nome del pool")],
                    &[("A.B.C.D", "Primo indirizzo")],
                    &[("A.B.C.D", "Ultimo indirizzo")],
                    &[("netmask", "Maschera della rete"), ("prefix-length", "Lunghezza del prefisso")],
                    &[("A.B.C.D", "Maschera (o <1-32> con prefix-length)")],
                ],
            ),
            Some(Some("inside")) => {
                let r = &r[1..];
                match r.len() {
                    0 => o(&[("source", "Traduce l'indirizzo sorgente")]),
                    1 => o(&[("list", "Indirizzi scelti da un'ACL (NAT dinamico / PAT)"), ("static", "Traduzione fissa 1:1")]),
                    _ => match resolve(r[1], &["list", "static"]) {
                        Some("static") => linear(&r[2..], &[&[("A.B.C.D", "Indirizzo locale (interno)")], &[("A.B.C.D", "Indirizzo globale (pubblico)")]]),
                        Some(_) => match r.len() {
                            2 => {
                                let mut v = o(&[("<1-199>", "Numero dell'ACL"), ("WORD", "Nome dell'ACL")]);
                                v.extend(acl_names(net, dev, None));
                                v
                            }
                            3 => o(&[("interface", "Usa l'indirizzo di un'interfaccia"), ("pool", "Usa un pool NAT")]),
                            4 if resolve(r[3], &["interface"]).is_some() => iface_names(net, dev),
                            4 => o(&[("WORD", "Nome del pool")]),
                            5 => o(&[("overload", "PAT: più host condividono un indirizzo"), (CR, "")]),
                            _ => cr(),
                        },
                        None => vec![],
                    },
                }
            }
            _ => cr(),
        },
        _ => cr(),
    }
}

/// Opzioni dopo `permit|deny|remark ...` di una regola ACL.
pub(crate) fn acl_rule_next(ext: bool, t: &[&str]) -> Vec<Opt> {
    let Some(first) = t.first() else {
        return o(&[("deny", "Blocca i pacchetti che corrispondono"), ("permit", "Lascia passare i pacchetti che corrispondono"), ("remark", "Commento")]);
    };
    let a = first.to_ascii_lowercase();
    if a.len() >= 3 && "remark".starts_with(&a) {
        return o(&[("LINE", "Testo del commento")]);
    }
    if !((a.len() >= 2 && "permit".starts_with(&a)) || "deny".starts_with(&a)) {
        return vec![];
    }
    match acl_walk(ext, &t[1..]) {
        Err(v) => v,
        Ok(()) => cr(),
    }
}

fn addr_opts(what: &str) -> Vec<Opt> {
    vec![
        ("A.B.C.D".into(), format!("Indirizzo di {what} (seguito dalla wildcard)")),
        ("any".into(), format!("Qualsiasi {what}")),
        ("host".into(), format!("Un solo host di {what}")),
    ]
}

/// Scorre un indirizzo (any | host A | A W). `Err` = servono queste opzioni adesso.
fn walk_addr(t: &[&str], i: &mut usize, what: &str, standard: bool, after: &dyn Fn() -> Vec<Opt>) -> Result<(), Vec<Opt>> {
    let Some(tok) = t.get(*i) else { return Err(addr_opts(what)) };
    let l = tok.to_ascii_lowercase();
    if l == "any" {
        *i += 1;
        return Ok(());
    }
    if l == "host" {
        if *i + 1 >= t.len() {
            return Err(vec![("A.B.C.D".into(), format!("Indirizzo dell'host di {what}"))]);
        }
        *i += 2;
        return Ok(());
    }
    if tok.parse::<Ipv4Addr>().is_err() {
        return Err(vec![]);
    }
    match t.get(*i + 1) {
        None => {
            let mut v = vec![("A.B.C.D".to_string(), format!("Wildcard mask di {what} (es. 0.0.0.255 per una /24)"))];
            if standard {
                v.extend(after());
            }
            Err(v)
        }
        Some(w) if w.parse::<Ipv4Addr>().is_ok() => {
            *i += 2;
            Ok(())
        }
        Some(_) if standard => {
            *i += 1;
            Ok(())
        }
        Some(_) => Err(vec![]),
    }
}

fn port_opts() -> Vec<Opt> {
    let mut v = vec![("<0-65535>".to_string(), "Numero di porta".to_string())];
    let mut seen = std::collections::BTreeSet::new();
    for (name, n) in PORT_NAMES {
        if seen.insert(name) {
            v.push((name.to_string(), format!("Porta {n}")));
        }
    }
    v
}

fn port_op_opts() -> Vec<Opt> {
    o(&[
        ("eq", "Porta uguale a"),
        ("gt", "Porta maggiore di"),
        ("lt", "Porta minore di"),
        ("neq", "Porta diversa da"),
        ("range", "Intervallo di porte"),
    ])
}

/// Scorre un confronto di porte facoltativo. `Err` = servono queste opzioni adesso.
fn walk_port(t: &[&str], i: &mut usize, then: &dyn Fn() -> Vec<Opt>) -> Result<(), Vec<Opt>> {
    let Some(tok) = t.get(*i) else {
        let mut v = port_op_opts();
        v.extend(then());
        return Err(v);
    };
    let need = match tok.to_ascii_lowercase().as_str() {
        "eq" | "gt" | "lt" | "neq" => 1,
        "range" => 2,
        _ => return Ok(()),
    };
    for k in 0..need {
        if t.get(*i + 1 + k).is_none() {
            return Err(port_opts());
        }
    }
    *i += 1 + need;
    Ok(())
}

fn acl_walk(ext: bool, t: &[&str]) -> Result<(), Vec<Opt>> {
    let mut i = 0;
    let end_opts = |extra: &[(&str, &str)]| {
        let mut v = o(extra);
        v.extend(o(&[("log", "Registra le corrispondenze"), (CR, "")]));
        v
    };
    if !ext {
        walk_addr(t, &mut i, "origine", true, &|| end_opts(&[]))?;
        return if i >= t.len() { Err(end_opts(&[])) } else { Ok(()) };
    }
    let Some(p) = t.first() else {
        let mut v = o(&[("<0-255>", "Numero del protocollo IP")]);
        v.extend(o(&[
            ("icmp", "ICMP (ping, unreachable, …)"),
            ("ip", "Qualsiasi pacchetto IP"),
            ("tcp", "TCP (si possono indicare le porte)"),
            ("udp", "UDP (si possono indicare le porte)"),
        ]));
        v.extend(OTHER_PROTOCOLS.iter().map(|(n, _)| (n.to_string(), "Accettato, nel simulatore non c'è questo traffico".to_string())));
        return Err(v);
    };
    let proto = p.to_ascii_lowercase();
    i = 1;
    let ports = proto == "tcp" || proto == "udp";
    walk_addr(t, &mut i, "origine", false, &Vec::new)?;
    if ports {
        walk_port(t, &mut i, &|| addr_opts("destinazione"))?;
    }
    walk_addr(t, &mut i, "destinazione", false, &Vec::new)?;
    let extra: Vec<(&str, &str)> = match proto.as_str() {
        "tcp" => vec![("established", "Solo connessioni già aperte")],
        "icmp" => ICMP_TYPES.iter().map(|(n, _)| (*n, "Tipo di messaggio ICMP")).collect(),
        _ => vec![],
    };
    if ports {
        walk_port(t, &mut i, &|| end_opts(&extra))?;
    }
    if i >= t.len() {
        return Err(end_opts(&extra));
    }
    Err(cr())
}

fn acl_mode_next(ext: bool, w: &[&str]) -> Option<Vec<Opt>> {
    if w[0].parse::<u32>().is_ok() {
        return Some(acl_rule_next(ext, &w[1..]));
    }
    let l = w[0].to_ascii_lowercase();
    if l.len() >= 2 && "no".starts_with(&l) {
        return Some(match w.len() {
            1 => {
                let mut v = o(&[("<1-2147483647>", "Numero di sequenza della regola da eliminare")]);
                v.extend(acl_rule_next(ext, &[]));
                v
            }
            _ if w[1].parse::<u32>().is_ok() => cr(),
            _ => acl_rule_next(ext, &w[1..]),
        });
    }
    let v = acl_rule_next(ext, w);
    if v.is_empty() { None } else { Some(v) }
}

fn iface_next(net: &Network, dev: DeviceId, ifs: &[usize], w: &[&str]) -> Option<Vec<Opt>> {
    let d = &net.devices[&dev];
    let kind = d.kind;
    let cmds = commands(&CliMode::Iface(ifs.to_vec()), kind);
    let cmd = resolve(w[0], &keys(&cmds))?;
    let serial = ifs.first().and_then(|i| d.interfaces.get(*i)).is_some_and(|i| i.is_serial());
    let rest = &w[1..];
    Some(match cmd {
        "ip" => match rest.first().map(|x| resolve(x, &["access-group", "address", "helper-address", "nat"])) {
            None => {
                let mut v = o(&[("address", "Indirizzo IP dell'interfaccia"), ("helper-address", "Relay DHCP verso un server")]);
                if kind.is_router() {
                    v.insert(0, ("access-group".into(), "Applica un'ACL all'interfaccia (in | out)".into()));
                    v.push(("nat".into(), "Lato NAT: inside | outside".into()));
                }
                v
            }
            Some(Some("address")) => match rest.get(1) {
                Some(x) if x.eq_ignore_ascii_case("dhcp") => cr(),
                _ => linear(&rest[1..], &[&[("A.B.C.D", "Indirizzo IP"), ("dhcp", "Indirizzo dal server DHCP")], &[("A.B.C.D", "Subnet mask (es. 255.255.255.0)")]]),
            },
            Some(Some("access-group")) => match rest.len() {
                1 => {
                    let mut v = o(&[("<1-199>", "Numero dell'ACL"), ("WORD", "Nome dell'ACL")]);
                    v.extend(acl_names(net, dev, None));
                    v
                }
                2 => o(&[("in", "Filtra i pacchetti che entrano nell'interfaccia"), ("out", "Filtra i pacchetti che escono dall'interfaccia")]),
                _ => cr(),
            },
            Some(Some("helper-address")) => linear(&rest[1..], &[&[("A.B.C.D", "Indirizzo del server DHCP")]]),
            Some(Some("nat")) => linear(&rest[1..], &[&[("inside", "Rete interna (privata)"), ("outside", "Rete esterna (pubblica)")]]),
            _ => cr(),
        },
        "ipv6" => match rest.first().map(|x| resolve(x, &["address", "enable"])) {
            None => o(&[("address", "Indirizzo IPv6"), ("enable", "Solo indirizzo link-local")]),
            Some(Some("address")) => linear(
                &rest[1..],
                &[
                    &[("X:X:X:X::X/<0-128>", "Indirizzo e prefisso (es. 2001:DB8:1::1/64)"), ("X:X:X:X::X", "Indirizzo link-local (con link-local)"), ("autoconfig", "SLAAC")],
                    &[("eui-64", "Parte host dal MAC"), ("link-local", "Indirizzo link-local"), (CR, "")],
                ],
            ),
            _ => cr(),
        },
        "switchport" => {
            let sub = rest.first().map(|x| resolve(x, &["access", "mode", "nonegotiate", "port-security", "trunk", "voice"]));
            let r = rest.get(1..).unwrap_or(&[]);
            match sub {
                None => o(&[
                    ("access", "Porta di accesso: access vlan N"),
                    ("mode", "access | trunk"),
                    ("nonegotiate", "Niente DTP (accettato)"),
                    ("port-security", "Sicurezza della porta (accettato)"),
                    ("trunk", "Porta trunk: native vlan, allowed vlan"),
                    ("voice", "VLAN voce (accettato)"),
                ]),
                Some(Some("mode")) => linear(r, &[&[("access", "Porta di accesso (una VLAN)"), ("dynamic", "DTP (come access)"), ("trunk", "Porta trunk (più VLAN, 802.1Q)")]]),
                Some(Some("access")) => linear(r, &[&[("vlan", "VLAN della porta")], &[("<1-4094>", "Numero della VLAN")]]),
                Some(Some("trunk")) => match r.first().map(|x| resolve(x, &["allowed", "encapsulation", "native"])) {
                    None => o(&[("allowed", "VLAN ammesse sul trunk"), ("encapsulation", "dot1q"), ("native", "VLAN nativa (senza tag)")]),
                    Some(Some("allowed")) => match r.len() {
                        1 => o(&[("vlan", "VLAN ammesse")]),
                        2 => o(&[
                            ("WORD", "Elenco di VLAN, es. 10,20-30"),
                            ("add", "Aggiunge VLAN all'elenco"),
                            ("all", "Tutte"),
                            ("except", "Tutte tranne"),
                            ("none", "Nessuna"),
                            ("remove", "Toglie VLAN dall'elenco"),
                        ]),
                        3 if resolve(r[2], &["add", "remove", "except"]).is_some() => o(&[("WORD", "Elenco di VLAN")]),
                        _ => cr(),
                    },
                    Some(Some("native")) => linear(&r[1..], &[&[("vlan", "VLAN nativa")], &[("<1-4094>", "Numero della VLAN")]]),
                    Some(Some(_)) => linear(&r[1..], &[&[("dot1q", "802.1Q")]]),
                    _ => vec![],
                },
                _ => cr(),
            }
        }
        "encapsulation" if serial => linear(rest, &[&[("hdlc", "HDLC"), ("ppp", "PPP")]]),
        "encapsulation" => linear(rest, &[&[("dot1Q", "IEEE 802.1Q (sottointerfacce)")], &[("<1-4094>", "VLAN della sottointerfaccia")], &[("native", "VLAN nativa (senza tag)"), (CR, "")]]),
        "description" => linear(rest, &[&[("LINE", "Testo della descrizione")]]),
        "speed" => linear(rest, &[&[("10", "10 Mb/s"), ("100", "100 Mb/s"), ("1000", "1000 Mb/s"), ("auto", "Automatica")]]),
        "duplex" => linear(rest, &[&[("auto", "Automatico"), ("full", "Full duplex"), ("half", "Half duplex")]]),
        "clock" => linear(rest, &[&[("rate", "Velocità di clock (lato DCE)")], &[("<300-4000000>", "Bit al secondo")]]),
        "bandwidth" => linear(rest, &[&[("<1-10000000>", "Banda in kbit/s")]]),
        _ => cr(),
    })
}

fn router_next(net: &Network, dev: DeviceId, w: &[&str]) -> Option<Vec<Opt>> {
    let cmds = commands(&CliMode::Router, net.devices[&dev].kind);
    let cmd = resolve(w[0], &keys(&cmds))?;
    let rest = &w[1..];
    Some(match cmd {
        "version" => linear(rest, &[&[("1", "RIP versione 1 (classful)"), ("2", "RIP versione 2 (classless)")]]),
        "network" => linear(rest, &[&[("A.B.C.D", "Rete classful da annunciare (es. 192.168.1.0)")]]),
        "passive-interface" => {
            if rest.is_empty() {
                iface_names(net, dev)
            } else {
                cr()
            }
        }
        "redistribute" => linear(rest, &[&[("connected", "Reti connesse"), ("static", "Rotte statiche")]]),
        "default-information" => linear(rest, &[&[("originate", "Annuncia la rotta di default")]]),
        _ => cr(),
    })
}

fn dhcp_next(w: &[&str]) -> Option<Vec<Opt>> {
    let cmd = resolve(w[0], &["default-router", "dns-server", "domain-name", "lease", "network", "option"])?;
    let rest = &w[1..];
    Some(match cmd {
        "network" => linear(rest, &[&[("A.B.C.D", "Indirizzo della rete")], &[("A.B.C.D", "Subnet mask")]]),
        "default-router" => linear(rest, &[&[("A.B.C.D", "Gateway dei client")]]),
        "dns-server" => linear(rest, &[&[("A.B.C.D", "Server DNS dei client")]]),
        "domain-name" => linear(rest, &[&[("WORD", "Dominio")]]),
        "lease" => linear(rest, &[&[("<0-365>", "Giorni"), ("infinite", "Senza scadenza")]]),
        _ => cr(),
    })
}

fn line_next(net: &Network, dev: DeviceId, w: &[&str]) -> Option<Vec<Opt>> {
    let cmds = commands(&CliMode::Line, net.devices[&dev].kind);
    let cmd = resolve(w[0], &keys(&cmds))?;
    let rest = &w[1..];
    Some(match cmd {
        "password" => linear(rest, &[&[("LINE", "La password")]]),
        "login" => linear(rest, &[&[("local", "Usa gli utenti locali (username)"), (CR, "")]]),
        "transport" => linear(rest, &[&[("input", "Protocolli in ingresso"), ("output", "Protocolli in uscita")], &[("all", "Tutti"), ("none", "Nessuno"), ("ssh", "SSH"), ("telnet", "Telnet")]]),
        "exec-timeout" => linear(rest, &[&[("<0-35791>", "Minuti")], &[("<0-2147483>", "Secondi"), (CR, "")]]),
        "access-class" => {
            let mut v = o(&[("<1-199>", "Numero dell'ACL"), ("WORD", "Nome dell'ACL")]);
            v.extend(acl_names(net, dev, Some(false)));
            match rest.len() {
                0 => v,
                1 => o(&[("in", "Connessioni in ingresso"), ("out", "Connessioni in uscita")]),
                _ => cr(),
            }
        }
        "logging" => linear(rest, &[&[("synchronous", "I messaggi non interrompono la riga")]]),
        "privilege" => linear(rest, &[&[("level", "Livello")], &[("<0-15>", "Livello di privilegio")]]),
        "history" => linear(rest, &[&[("size", "Numero di comandi")], &[("<0-256>", "Comandi")]]),
        _ => cr(),
    })
}

// ----------------------------------------------------------------------
// Filtri e completamento
// ----------------------------------------------------------------------

/// La parola `kw` comincia con il testo parziale `p`? (Per le interfacce vale anche
/// l'abbreviazione: `g0` corrisponde a `GigabitEthernet0/0`.)
pub(crate) fn kw_matches(kw: &str, p: &str) -> bool {
    let k = kw.to_ascii_lowercase();
    let l = p.to_ascii_lowercase();
    if k.starts_with(&l) {
        return true;
    }
    expand_iface_name(p).is_some_and(|e| k.starts_with(&e.to_ascii_lowercase()))
}

/// Testo dell'help per la riga `raw` (senza il `?` finale).
pub(crate) fn help_text(mode: &CliMode, net: &Network, dev: DeviceId, raw: &str) -> String {
    let kind = net.devices[&dev].kind;
    let partial = !raw.is_empty() && !raw.ends_with(char::is_whitespace);
    let toks: Vec<&str> = raw.split_whitespace().collect();
    let (done, part) = if partial { (&toks[..toks.len() - 1], toks.last().copied()) } else { (&toks[..], None) };
    let mut opts = if done.is_empty() { commands(mode, kind) } else { next_words(mode, net, dev, done) };
    if let Some(p) = part {
        opts.retain(|(k, _)| !is_placeholder(k) && k != CR && kw_matches(k, p));
    }
    if opts.is_empty() {
        return "% Unrecognized command".into();
    }
    // <cr> sempre in fondo.
    if let Some(i) = opts.iter().position(|(k, _)| k == CR) {
        let c = opts.remove(i);
        opts.push(c);
    }
    let width = opts.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0).clamp(8, 22);
    let mut out = String::new();
    for (k, d) in &opts {
        if d.is_empty() {
            out.push_str(&format!("  {k}\n"));
        } else {
            out.push_str(&format!("  {k:<width$}  {d}\n"));
        }
    }
    out
}

/// Completa l'ultima parola della riga (tasto Tab). `None` se non c'è niente da completare.
pub(crate) fn complete(mode: &CliMode, net: &Network, dev: DeviceId, line: &str) -> Option<String> {
    if line.trim().is_empty() || line.ends_with(char::is_whitespace) {
        return None;
    }
    let toks: Vec<&str> = line.split_whitespace().collect();
    let (done, part) = (&toks[..toks.len() - 1], *toks.last()?);
    let opts = if done.is_empty() { commands(mode, net.devices[&dev].kind) } else { next_words(mode, net, dev, done) };
    let cands: Vec<&str> = opts.iter().map(|(k, _)| k.as_str()).filter(|k| !is_placeholder(k) && *k != CR && kw_matches(k, part)).collect();
    let pick = match cands.as_slice() {
        [] => return None,
        [one] => format!("{one} "),
        many => {
            // Prefisso comune (senza distinguere maiuscole e minuscole).
            let first = many[0];
            let mut n = first.len();
            for c in &many[1..] {
                n = n.min(first.bytes().zip(c.bytes()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
            }
            let common = &first[..n];
            if common.chars().count() <= part.chars().count() {
                return None;
            }
            common.to_string()
        }
    };
    let start = line.len() - part.len();
    Some(format!("{}{pick}", &line[..start]))
}
