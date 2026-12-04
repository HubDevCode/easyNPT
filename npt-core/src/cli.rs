//! Riga di comando in stile IOS per router e switch.
//!
//! Supporta le abbreviazioni (`conf t`, `int g0/0`, `sh ip int br`), l'help
//! contestuale con `?`, `do` nelle modalità di configurazione e `no` per
//! annullare i comandi.

use crate::acl::{numbered_kind, parse_rule, parse_rule_warn, Acl, AclRule};
use crate::clihelp;
use crate::addr::{classful_network, is_link_local6, mask_to_prefix, Ipv4Cidr, Ipv6Cidr};
use crate::device::{
    expand_iface_name, format_vlan_list, parse_vlan_list, short_iface_name, DeviceId, DhcpPool, IfaceKind, PortMode,
    RipConfig, RouteKind, StaticRoute, StaticRoute6,
};
use crate::ipv6::parse_ipv6_cidr;
use crate::nat::{NatPool, NatRule, NatSide, NatStatic, NatTarget};
use crate::sim::{validate_host_ip, Endpoint, Network, PingStatus, REALTIME_MAX_TICKS};
use std::fmt::Write as _;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Clone, Debug, PartialEq)]
pub enum CliMode {
    User,
    Enable,
    Config,
    Iface(Vec<usize>),
    Vlan(Vec<u16>),
    DhcpPool(String),
    /// `router rip`
    Router,
    /// `ip access-list standard|extended NOME`
    Acl { name: String, extended: bool },
    Line,
    /// In attesa della password di `enable`.
    EnablePassword,
}

#[derive(Clone, Debug)]
pub struct CliSession {
    pub mode: CliMode,
    pub history: Vec<String>,
    /// Negli errori disegna il segno `^` sotto la parola sbagliata (allineato al prompt).
    /// Disattivato quando i comandi non vengono mostrati in una console.
    pub caret: bool,
}

impl Default for CliSession {
    fn default() -> Self {
        Self::new()
    }
}

const INVALID: &str = "% Invalid input detected.";
pub(crate) const INCOMPLETE: &str = "% Incomplete command.";
/// Inizio di un errore "Invalid input" che sa dove si trova la parola sbagliata.
const MARK: char = '\u{1}';

type Res = Result<String, String>;

const NO_REMOTE: &str = "% Le connessioni remote (telnet, ssh) non sono simulate in NPT easy: apri la CLI del dispositivo con un doppio clic.";
const ERASE: &str = "Erasing the nvram filesystem will remove all configuration files! Continue? [confirm]\n[OK]\nErase of nvram: complete\n\
% In NPT easy la configurazione si salva con il file .npt: erase non cancella la configurazione in uso.";

/// Errore "Invalid input" con il segno `^` sotto `tok` e un suggerimento facoltativo.
/// `tok` deve essere una fetta della riga passata a [`CliSession::execute`]: la posizione
/// si ricava dall'indirizzo in memoria della parola.
pub(crate) fn invalid_at(tok: &str, hint: &str) -> String {
    format!("{MARK}{}{MARK}{hint}", tok.as_ptr() as usize)
}

fn is_invalid(e: &str) -> bool {
    e == INVALID || e.starts_with(MARK)
}

/// Indirizzo della parola sbagliata (per scegliere l'errore più "avanti" nella riga).
fn err_addr(e: &str, t: &[&str]) -> usize {
    match e.strip_prefix(MARK) {
        Some(rest) => rest.split(MARK).next().and_then(|a| a.parse().ok()).unwrap_or(0),
        None if e == INVALID => t[0].as_ptr() as usize,
        None => 0,
    }
}

/// Tra due errori vince quello con un suggerimento, poi quello più avanti nella riga.
fn err_rank(e: &str, t: &[&str]) -> (bool, usize) {
    (e.strip_prefix(MARK).and_then(|r| r.split_once(MARK)).is_some_and(|(_, h)| !h.is_empty()), err_addr(e, t))
}

/// L'output di un comando è un errore? (Gli avvisi "% Attenzione" e i messaggi
/// informativi come "% Access VLAN does not exist. Creating vlan" non lo sono.)
pub fn is_error(out: &str) -> bool {
    let first = out.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    (first.starts_with('%') || first.starts_with('^'))
        && !first.starts_with("% Attenzione")
        && !first.contains("Creating vlan")
        && !first.starts_with("%DHCP")
        && !first.starts_with("%IPV6")
}

/// Sceglie la parola chiave che inizia con `tok` (abbreviazioni univoche).
fn pick<'a>(tok: &str, options: &[&'a str]) -> Result<&'a str, String> {
    let t = tok.to_ascii_lowercase();
    if let Some(o) = options.iter().find(|o| **o == t) {
        return Ok(o);
    }
    let m: Vec<&&str> = options.iter().filter(|o| o.starts_with(&t)).collect();
    match m.len() {
        0 => Err(invalid_at(tok, "")),
        1 => Ok(m[0]),
        _ => Err(format!("% Ambiguous command: \"{tok}\"")),
    }
}

/// Parola chiave abbreviata, senza errore.
fn is_kw(tok: &str, kw: &str, min: usize) -> bool {
    let t = tok.to_ascii_lowercase();
    t.len() >= min && kw.starts_with(&t)
}

/// Separa i filtri `| include TESTO`, `| begin`, `| exclude`, `| section` dei comandi show.
fn split_pipe(line: &str) -> (&str, Option<&str>) {
    let lower = line.to_ascii_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    let second = lower.split_whitespace().nth(1).unwrap_or("");
    let is_show = |w: &str| w.len() >= 2 && "show".starts_with(w);
    let show = is_show(first) || (first.len() >= 2 && "do".starts_with(first) && is_show(second));
    match line.find('|') {
        Some(p) if show => (&line[..p], Some(&line[p + 1..])),
        _ => (line, None),
    }
}

fn apply_filter(out: &str, filter: &str) -> Res {
    let toks: Vec<&str> = filter.split_whitespace().collect();
    let kind = pick(arg(&toks, 0)?, &["begin", "exclude", "include", "section"])?;
    let pat = toks[1..].join(" ");
    if pat.is_empty() {
        return Err(INCOMPLETE.into());
    }
    let lines: Vec<&str> = out.lines().collect();
    let kept: Vec<&str> = match kind {
        "include" => lines.into_iter().filter(|l| l.contains(&pat)).collect(),
        "exclude" => lines.into_iter().filter(|l| !l.contains(&pat)).collect(),
        "begin" => lines.iter().position(|l| l.contains(&pat)).map(|i| lines[i..].to_vec()).unwrap_or_default(),
        _ => {
            // Sezioni della configurazione: la riga che contiene il testo e quelle rientrate che la seguono.
            let mut v = Vec::new();
            let mut inside = false;
            for l in lines {
                if !l.starts_with(' ') {
                    inside = l.contains(&pat);
                }
                if inside || (l.starts_with(' ') && l.contains(&pat)) {
                    v.push(l);
                }
            }
            v
        }
    };
    Ok(kept.join("\n"))
}

fn arg<'a>(t: &[&'a str], i: usize) -> Result<&'a str, String> {
    t.get(i).copied().ok_or_else(|| INCOMPLETE.to_string())
}

fn parse_ip(s: &str) -> Result<Ipv4Addr, String> {
    s.parse().map_err(|_| format!("% Invalid IP address: {s}"))
}

/// Accetta una maschera puntata o `/nn`.
/// Numero di VLAN valido (1-4094).
fn vlan_id(s: &str) -> Result<u16, String> {
    s.parse().ok().filter(|v| (1..=4094).contains(v)).ok_or_else(|| format!("% VLAN non valida: {s} (1-4094)"))
}

fn parse_mask(s: &str) -> Result<u8, String> {
    if let Some(p) = s.strip_prefix('/') {
        return p.parse::<u8>().ok().filter(|p| *p <= 32).ok_or_else(|| format!("% Invalid mask: {s}"));
    }
    mask_to_prefix(parse_ip(s)?).map_err(|_| format!("% Invalid mask: {s}"))
}

fn simple_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("$npt${h:016x}")
}

impl CliSession {
    pub fn new() -> Self {
        Self { mode: CliMode::User, history: Vec::new(), caret: true }
    }

    /// Sessione già in modalità di configurazione, per eseguire comandi generati
    /// dall'interfaccia grafica (gli errori non hanno il segno `^`).
    pub fn config_session() -> Self {
        Self { mode: CliMode::Config, history: Vec::new(), caret: false }
    }

    /// Completa l'ultima parola della riga (tasto Tab), come in IOS.
    pub fn complete(&self, net: &Network, dev: DeviceId, line: &str) -> Option<String> {
        if self.mode == CliMode::EnablePassword || !net.devices.contains_key(&dev) {
            return None;
        }
        clihelp::complete(&self.mode, net, dev, line)
    }

    /// Testo mostrato all'apertura della console.
    pub fn greeting(&self, net: &Network, dev: DeviceId) -> String {
        let d = &net.devices[&dev];
        let mut s = String::new();
        if let Some(b) = &d.banner {
            s.push_str(b);
            s.push('\n');
        }
        s.push_str(&format!("{} — console di {} ({})\nDigita ? per l'elenco dei comandi.\n", d.kind.model(), d.name, d.kind.label()));
        s
    }

    pub fn prompt(&self, net: &Network, dev: DeviceId) -> String {
        let d = &net.devices[&dev];
        let name = &d.name;
        match &self.mode {
            CliMode::User => format!("{name}>"),
            CliMode::Enable => format!("{name}#"),
            CliMode::Config => format!("{name}(config)#"),
            CliMode::Iface(v) if v.len() > 1 => format!("{name}(config-if-range)#"),
            CliMode::Iface(v) => match v.first().and_then(|i| d.interfaces.get(*i)).map(|i| i.kind) {
                Some(IfaceKind::Sub { .. }) => format!("{name}(config-subif)#"),
                _ => format!("{name}(config-if)#"),
            },
            CliMode::Vlan(_) => format!("{name}(config-vlan)#"),
            CliMode::DhcpPool(_) => format!("{name}(dhcp-config)#"),
            CliMode::Router => format!("{name}(config-router)#"),
            CliMode::Acl { extended: false, .. } => format!("{name}(config-std-nacl)#"),
            CliMode::Acl { extended: true, .. } => format!("{name}(config-ext-nacl)#"),
            CliMode::Line => format!("{name}(config-line)#"),
            CliMode::EnablePassword => "Password: ".into(),
        }
    }

    /// Esegue una riga e restituisce l'output da mostrare.
    pub fn execute(&mut self, net: &mut Network, dev: DeviceId, line: &str) -> String {
        if self.mode == CliMode::EnablePassword {
            let ok = net.devices[&dev].enable_secret.as_deref() == Some(line.trim());
            self.mode = if ok { CliMode::Enable } else { CliMode::User };
            return if ok { String::new() } else { "% Bad secret".into() };
        }
        // Interfacce rimosse altrove (es. da un'altra finestra): la modalità non è più valida.
        if let CliMode::Iface(v) = &self.mode {
            let n = net.devices.get(&dev).map_or(0, |d| d.interfaces.len());
            if v.iter().any(|i| *i >= n) {
                self.mode = CliMode::Config;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        // Prima di ogni comando la rete completa la convergenza (Wi-Fi, RIP).
        net.converge();
        self.history.push(trimmed.to_string());
        if let Some(before) = line.trim_start().strip_suffix('?') {
            return clihelp::help_text(&self.mode, net, dev, before);
        }
        let prompt = self.prompt(net, dev);
        let (cmd, filter) = split_pipe(trimmed);
        let toks: Vec<&str> = cmd.split_whitespace().collect();
        if toks.is_empty() {
            return INCOMPLETE.into();
        }
        if toks.len() == 1 && toks[0].eq_ignore_ascii_case("help") {
            return self.help_command(net, dev);
        }
        let mode = self.mode.clone();
        let res = self.run(net, dev, &toks).and_then(|out| match filter {
            Some(f) => apply_filter(&out, f),
            None => Ok(out),
        });
        match res {
            Ok(s) => s,
            Err(e) => self.format_error(net, dev, &mode, line, &prompt, &toks, e),
        }
    }

    /// Trasforma un errore "Invalid input" nel formato IOS, con il segno `^`
    /// sotto la parola sbagliata e, se serve, un suggerimento in italiano.
    #[allow(clippy::too_many_arguments)]
    fn format_error(&self, net: &Network, dev: DeviceId, mode: &CliMode, line: &str, prompt: &str, toks: &[&str], e: String) -> String {
        let (addr, mut hint) = match e.strip_prefix(MARK) {
            Some(rest) => {
                let (a, h) = rest.split_once(MARK).unwrap_or((rest, ""));
                (a.parse::<usize>().unwrap_or(0), h.to_string())
            }
            None if e == INVALID => (toks[0].as_ptr() as usize, String::new()),
            None => return e,
        };
        let base = line.as_ptr() as usize;
        let first = toks[0].as_ptr() as usize - base;
        let off = if addr >= base && addr < base + line.len() { addr - base } else { first };
        let idx = toks.iter().position(|t| t.as_ptr() as usize - base == off);
        // Errore sulla parola del comando (anche dopo "no" o "do"): suggerisce dove si usa.
        let cmd_word = match idx {
            Some(0) => Some(toks[0]),
            Some(1) if is_kw(toks[0], "no", 2) || is_kw(toks[0], "do", 2) => Some(toks[1]),
            _ => None,
        };
        if hint.is_empty()
            && let Some(w) = cmd_word
        {
            let in_do = idx == Some(1) && is_kw(toks[0], "do", 2);
            hint = self.mode_hint(net, dev, if in_do { &CliMode::Enable } else { mode }, w);
        }
        let mut s = String::new();
        if self.caret {
            let col = prompt.chars().count() + line[..off].chars().count();
            s.push_str(&" ".repeat(col));
            s.push_str("^\n% Invalid input detected at '^' marker.");
        } else {
            let word = line[off..].split_whitespace().next().unwrap_or("");
            s.push_str(&format!("% Invalid input detected at '{word}'."));
        }
        if !hint.is_empty() {
            s.push_str("\n% ");
            s.push_str(&hint);
        }
        s
    }

    /// Suggerimento per un comando che non esiste nella modalità attuale.
    fn mode_hint(&self, net: &Network, dev: DeviceId, mode: &CliMode, word: &str) -> String {
        let d = &net.devices[&dev];
        let kind = d.kind;
        let name = &d.name;
        let w = word.to_ascii_lowercase();
        let has = |m: &CliMode| {
            clihelp::commands(m, kind).iter().any(|(k, _)| !k.starts_with('<') && (*k == w || (w.len() >= 3 && k.starts_with(&w))))
        };
        let exec = matches!(mode, CliMode::User | CliMode::Enable);
        // Come arrivare alla configurazione globale dalla modalità attuale.
        let to_config = match mode {
            CliMode::User => "digita enable e poi configure terminal",
            CliMode::Enable => "digita configure terminal",
            _ => "",
        };
        let then = |dest: &str| match mode {
            CliMode::User => format!("enable, configure terminal e poi {dest}"),
            CliMode::Enable => format!("configure terminal e poi {dest}"),
            _ => dest.to_string(),
        };
        match w.as_str() {
            "acl" => {
                return format!(
                    "Il comando si chiama access-list e si usa in configurazione globale{}.\n  Esempio: access-list 110 deny ip host 192.168.1.2 host 192.168.2.2",
                    if exec { format!(" ({to_config})") } else { String::new() }
                )
            }
            "ipconfig" | "ifconfig" => return "Sul router o sullo switch usa show ip interface brief (ipconfig è un comando dei PC).".into(),
            "tracert" => return "Sul router si usa traceroute.".into(),
            "quit" | "close" => return "Per uscire usa exit (risale di un livello) oppure end (torna alla modalità privilegiata #).".into(),
            "configure" | "conf" if !exec => return "Sei già in modalità di configurazione.".into(),
            _ => {}
        }
        if !exec && has(&CliMode::Enable) && !has(mode) && !has(&CliMode::Config) {
            return format!("In configurazione i comandi della modalità privilegiata si scrivono con do davanti (es. do {w} …), oppure torna a {name}# con end.");
        }
        if *mode == CliMode::User && has(&CliMode::Enable) {
            return format!("\"{word}\" si usa in modalità privilegiata: digita prima enable (il prompt diventa {name}#).");
        }
        if exec && has(&CliMode::Config) {
            return format!("\"{word}\" è un comando di configurazione: {to_config} (il prompt diventa {name}(config)#).");
        }
        if !matches!(mode, CliMode::Iface(_)) && has(&CliMode::Iface(vec![])) {
            return format!("\"{word}\" si usa nella configurazione di un'interfaccia: {}.", then("interface NOME (es. interface g0/0)"));
        }
        if matches!(w.as_str(), "permit" | "deny" | "remark" | "per" | "perm" | "permi" | "den") && !matches!(mode, CliMode::Acl { .. }) {
            return format!(
                "permit e deny si usano dentro un'ACL con nome ({}), oppure in configurazione globale con la riga completa: access-list 110 deny ip ORIGINE DESTINAZIONE",
                then("ip access-list extended NOME")
            );
        }
        if kind.is_router() && *mode != CliMode::Router && has(&CliMode::Router) {
            return format!("\"{word}\" si usa nella configurazione di RIP: {}.", then("router rip"));
        }
        if !matches!(mode, CliMode::DhcpPool(_)) && has(&CliMode::DhcpPool(String::new())) {
            return format!("\"{word}\" si usa dentro un pool DHCP: {}.", then("ip dhcp pool NOME"));
        }
        if *mode != CliMode::Line && has(&CliMode::Line) {
            return format!("\"{word}\" si usa nella configurazione delle linee: {}.", then("line console 0 (oppure line vty 0 4)"));
        }
        if kind.is_l2() && !matches!(mode, CliMode::Vlan(_)) && has(&CliMode::Vlan(vec![])) {
            return format!("\"{word}\" si usa nella configurazione di una VLAN: {}.", then("vlan N"));
        }
        "Digita ? per vedere i comandi di questa modalità (oppure help).".into()
    }

    /// Il comando `help`, disponibile in tutte le modalità.
    fn help_command(&self, net: &Network, dev: DeviceId) -> String {
        let where_ = match &self.mode {
            CliMode::User => "modalità utente: puoi solo guardare (show, ping). Con enable passi alla modalità privilegiata",
            CliMode::Enable => "modalità privilegiata: con configure terminal entri nella configurazione",
            CliMode::Config => "configurazione globale: da qui entri in un'interfaccia (interface g0/0), in RIP (router rip), in un'ACL con nome, …",
            CliMode::Iface(_) => "configurazione di interfaccia: exit torna alla configurazione globale, end alla modalità privilegiata",
            CliMode::Acl { .. } => "configurazione di un'ACL con nome: scrivi le regole permit/deny, una per riga",
            _ => "sottomodalità di configurazione: exit torna alla configurazione globale, end alla modalità privilegiata",
        };
        let mut s = String::from(
            "Puoi chiedere aiuto in qualsiasi momento con il punto di domanda '?':\n\
             \x20 ?            elenca i comandi della modalità in cui ti trovi\n\
             \x20 show ?       elenca le parole che possono seguire (help completo)\n\
             \x20 sh?          elenca i comandi che iniziano con \"sh\" (help parziale)\n\
             \x20 Tab          completa la parola che stai scrivendo\n\
             \x20 ↑ / ↓        richiama i comandi già digitati\n\
             Le parole si possono abbreviare finché non sono ambigue: conf t, int g0/0, sh ip int br.\n\
             I filtri | include, | begin, | exclude, | section restringono l'output dei comandi show.\n\n",
        );
        let _ = writeln!(s, "Ora sei in {where_} ({}).\n\nComandi disponibili qui:", self.prompt(net, dev).trim_end());
        s.push_str(&clihelp::help_text(&self.mode, net, dev, ""));
        s
    }

    fn run(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        match self.mode.clone() {
            CliMode::User => self.user_cmd(net, dev, t),
            CliMode::Enable => self.enable_cmd(net, dev, t),
            CliMode::EnablePassword => Ok(String::new()),
            mode => {
                let first = t[0].to_ascii_lowercase();
                if "do".starts_with(&first) && first.len() >= 2 && t.len() > 1 {
                    return self.enable_cmd(net, dev, &t[1..]);
                }
                if let Ok(k) = pick(&first, &["end", "exit"]) {
                    if t.len() == 1 {
                        self.mode = match (k, &mode) {
                            ("end", _) | (_, CliMode::Config) => CliMode::Enable,
                            _ => CliMode::Config,
                        };
                        return Ok(String::new());
                    }
                }
                let sub = match &mode {
                    CliMode::Iface(ifs) => Some(self.iface_cmd(net, dev, ifs.clone(), t)),
                    CliMode::Vlan(v) => Some(self.vlan_cmd(net, dev, v.clone(), t)),
                    CliMode::DhcpPool(p) => Some(self.dhcp_cmd(net, dev, p.clone(), t)),
                    CliMode::Router => Some(self.router_cmd(net, dev, t)),
                    CliMode::Acl { name, extended } => Some(self.acl_cmd(net, dev, name, *extended, t)),
                    CliMode::Line => Some(self.line_cmd(t)),
                    _ => None,
                };
                match sub {
                    // Come su IOS, i comandi globali funzionano anche nelle sottomodalità.
                    // Se il comando non va bene in nessuna delle due, si mostra l'errore con
                    // un suggerimento o, altrimenti, quello arrivato più avanti nella riga.
                    Some(Err(e)) if is_invalid(&e) => match self.config_cmd(net, dev, t) {
                        Err(g) if is_invalid(&g) && err_rank(&g, t) < err_rank(&e, t) => Err(e),
                        r => r,
                    },
                    Some(r) => r,
                    None => self.config_cmd(net, dev, t),
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Modalità utente e privilegiata
    // ------------------------------------------------------------------

    fn user_cmd(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        match pick(t[0], &["enable", "exit", "logout", "ping", "traceroute", "show", "terminal", "telnet", "ssh", "connect", "disconnect", "resume"])? {
            "enable" => {
                if net.devices[&dev].enable_secret.is_some() {
                    self.mode = CliMode::EnablePassword;
                } else {
                    self.mode = CliMode::Enable;
                }
                Ok(String::new())
            }
            "exit" | "logout" => Ok("\nSessione chiusa. Premi INVIO per ricominciare.".into()),
            "ping" => self.ping(net, dev, t),
            "traceroute" => self.traceroute(net, dev, t),
            "show" => self.show(net, dev, &t[1..]),
            "terminal" => Ok(String::new()),
            _ => Ok(NO_REMOTE.into()),
        }
    }

    fn enable_cmd(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        let cmds = [
            "configure", "disable", "exit", "logout", "show", "ping", "traceroute", "copy", "write", "clear", "reload", "enable", "terminal",
            "clock", "debug", "undebug", "no", "erase", "dir", "telnet", "ssh", "connect", "disconnect", "resume", "setup",
        ];
        match pick(t[0], &cmds)? {
            "configure" => {
                if let Some(x) = t.get(1) {
                    pick(x, &["terminal"])?;
                }
                self.mode = CliMode::Config;
                Ok("Enter configuration commands, one per line.  End with CNTL/Z.".into())
            }
            "disable" | "exit" | "logout" => {
                self.mode = CliMode::User;
                Ok(String::new())
            }
            "enable" => Ok(String::new()),
            "show" => self.show(net, dev, &t[1..]),
            "ping" => self.ping(net, dev, t),
            "traceroute" => self.traceroute(net, dev, t),
            "copy" => {
                let from = pick(arg(t, 1)?, &["running-config", "startup-config", "flash:", "tftp:", "ftp:"])?;
                let to = pick(arg(t, 2)?, &["running-config", "startup-config", "flash:", "tftp:", "ftp:"])?;
                match (from, to) {
                    ("running-config", "startup-config") => Ok("Destination filename [startup-config]? \nBuilding configuration...\n[OK]".into()),
                    ("startup-config", "running-config") => Ok("% In NPT easy la configurazione in uso e quella di avvio coincidono: non c'è nulla da copiare.".into()),
                    _ => Ok("% Server TFTP/FTP e file della flash non sono simulati in NPT easy.".into()),
                }
            }
            "write" => match t.get(1).map(|x| pick(x, &["memory", "terminal", "erase"])).transpose()? {
                Some("terminal") => Ok(self.running_config(net, dev)),
                Some("erase") => Ok(ERASE.into()),
                _ => Ok("Building configuration...\n[OK]".into()),
            },
            "erase" => {
                pick(arg(t, 1)?, &["startup-config", "nvram:"])?;
                Ok(ERASE.into())
            }
            "terminal" | "clock" | "undebug" | "no" => Ok(String::new()),
            "debug" => Ok("% Il debug non è simulato in NPT easy: usa la modalità ⏱ Simulazione per seguire i pacchetti passo passo.".into()),
            "dir" => Ok(show_flash()),
            "setup" => Ok("% La configurazione guidata (setup) non è disponibile: usa configure terminal.".into()),
            "telnet" | "ssh" | "connect" | "disconnect" | "resume" => Ok(NO_REMOTE.into()),
            "reload" => {
                net.devices.get_mut(&dev).unwrap().state = Default::default();
                net.invalidate_routing();
                self.mode = CliMode::User;
                Ok("Riavvio del dispositivo... tabelle dinamiche azzerate.".into())
            }
            "clear" => {
                let what = pick(arg(t, 1)?, &["mac", "mac-address-table", "arp-cache", "ip", "access-list", "counters", "cdp"])?;
                let d = net.devices.get_mut(&dev).unwrap();
                match what {
                    "counters" | "cdp" => {}
                    "mac" | "mac-address-table" => d.state.mac_table.clear(),
                    "access-list" => d.state.acl_hits.clear(),
                    "ip" => match pick(arg(t, 2)?, &["nat", "route", "arp"])? {
                        "nat" => d.state.nat_table.clear(),
                        "route" => net.invalidate_routing(),
                        _ => d.state.arp_table.clear(),
                    },
                    _ => d.state.arp_table.clear(),
                }
                Ok(String::new())
            }
            _ => Err(INVALID.into()),
        }
    }

    fn ping(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        let target = arg(t, 1)?;
        let dst = net.resolve_blocking(dev, target).map_err(|e| format!("% Unrecognized host or address: {e}"))?;
        let mut out = format!("Type escape sequence to abort.\nSending 5, 100-byte ICMP Echos to {dst}, timeout is 2 seconds:\n");
        let mut ok = 0;
        for _ in 0..5 {
            let idx = net.ping_ttl(dev, dst, None)?;
            net.run_until_idle(REALTIME_MAX_TICKS);
            out.push(match &net.pings[idx].status {
                PingStatus::Success { .. } => {
                    ok += 1;
                    '!'
                }
                PingStatus::Failed(r) if r.contains("unreachable") => 'U',
                _ => '.',
            });
        }

        let _ = write!(out, "\nSuccess rate is {} percent ({ok}/5)", ok * 20);
        if ok > 0 {
            out.push_str(", round-trip min/avg/max = 0/0/1 ms");
        }
        Ok(out)
    }

    fn traceroute(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        let target = arg(t, 1)?;
        let dst = net.resolve_blocking(dev, target).map_err(|e| format!("% Unrecognized host or address: {e}"))?;
        let hops = net.traceroute(dev, dst, 30)?;
        let mut out = format!("Type escape sequence to abort.\nTracing the route to {dst}\n\n");
        for h in hops {
            match h.from {
                Some(ip) => writeln!(out, "  {:<3} {:<16} 0 msec    0 msec    0 msec", h.ttl, ip.to_string()),
                None => writeln!(out, "  {:<3} *    *    *", h.ttl),
            }
            .ok();
        }
        Ok(out)
    }

    // ------------------------------------------------------------------
    // show
    // ------------------------------------------------------------------

    fn show(&self, net: &Network, dev: DeviceId, t: &[&str]) -> Res {
        let what = pick(
            arg(t, 0)?,
            &[
                "running-config",
                "startup-config",
                "ip",
                "ipv6",
                "interfaces",
                "vlan",
                "mac",
                "mac-address-table",
                "arp",
                "version",
                "history",
                "cdp",
                "access-lists",
                "clock",
                "users",
                "flash:",
                "protocols",
                "controllers",
                "spanning-tree",
                "privilege",
                "hosts",
                "vtp",
                "terminal",
                "sessions",
            ],
        )?;
        let d = &net.devices[&dev];
        let l2_only = |ok: Res| if d.kind.is_l2() { ok } else { Err(invalid_at(t[0], "Questo comando esiste solo sugli switch.")) };
        match what {
            "running-config" | "startup-config" => match t.get(1) {
                Some(x) => {
                    pick(x, &["interface"])?;
                    let name = t[2..].join("");
                    if name.is_empty() {
                        return Err(INCOMPLETE.into());
                    }
                    let i = d.iface_by_name(&name).ok_or_else(|| invalid_at(t[2], "Interfaccia inesistente su questo dispositivo."))?;
                    Ok(self.running_config_iface(net, dev, i))
                }
                None => Ok(self.running_config(net, dev)),
            },
            "version" => Ok(format!(
                "{} — sistema operativo virtuale NPT easy {}\n{} è attivo da {} tick\n{} interfacce di rete\nConfiguration register is 0x2102",
                d.kind.model(),
                env!("CARGO_PKG_VERSION"),
                d.name,
                net.tick,
                d.interfaces.iter().filter(|i| i.is_physical()).count()
            )),
            "history" => Ok(self.history.join("\n")),
            "arp" => Ok(show_arp(net, dev)),
            "mac" | "mac-address-table" => Ok(show_mac(net, dev)),
            "vlan" => l2_only(Ok(show_vlan(net, dev))),
            "interfaces" => match t.get(1) {
                Some(x) if is_kw(x, "trunk", 1) => Ok(show_trunk(net, dev)),
                Some(x) if is_kw(x, "status", 2) => l2_only(Ok(show_interfaces_status(net, dev))),
                Some(x) if is_kw(x, "switchport", 2) => l2_only(Ok(show_interfaces_switchport(net, dev))),
                Some(_) => {
                    let name = t[1..].join("");
                    let i = d.iface_by_name(&name).ok_or_else(|| invalid_at(t[1], "Interfaccia inesistente su questo dispositivo."))?;
                    Ok(show_interface(net, dev, i))
                }
                None => Ok((0..d.interfaces.len()).map(|i| show_interface(net, dev, i)).collect::<Vec<_>>().join("\n")),
            },
            "access-lists" => show_acls(net, dev, t.get(1).copied()),
            "clock" => Ok(show_clock(net)),
            "users" => Ok("    Line       User       Host(s)              Idle       Location\n*  0 con 0                idle                 00:00:00".into()),
            "sessions" => Ok("% No connections open".into()),
            "terminal" => Ok("Line 0, Location: \"\", Type: \"\"\nLength: 24 lines, Width: 80 columns".into()),
            "flash:" => Ok(show_flash()),
            "protocols" => Ok(show_protocols(net, dev)),
            "controllers" => Ok(show_controllers(net, dev)),
            "spanning-tree" => l2_only(Ok(show_spanning_tree(net, dev))),
            "vtp" => l2_only(Ok(format!(
                "VTP Version capable             : 1 to 2\nVTP version running             : 1\nVTP Domain Name                 : \nVTP Pruning Mode                : Disabled\n\
                 VTP Operating Mode              : Transparent\nMaximum VLANs supported locally : 1005\nNumber of existing VLANs        : {}\n\
                 (VTP non è simulato in NPT easy: le VLAN si creano su ogni switch)",
                d.vlans.len()
            ))),
            "privilege" => Ok(format!("Current privilege level is {}", if self.mode == CliMode::User { 1 } else { 15 })),
            "hosts" => Ok(format!(
                "Default domain is not set\nName/address lookup uses domain service\nName servers are {}",
                d.dns_server.map(|g| g.to_string()).unwrap_or("255.255.255.255".into())
            )),
            "ipv6" => match pick(arg(t, 1)?, &["interface", "route", "neighbors"])? {
                "interface" => Ok(show_ipv6_int_brief(net, dev)),
                "route" => Ok(show_ipv6_route(net, dev)),
                _ => Ok(show_ipv6_neighbors(net, dev)),
            },
            "ip" => match pick(
                arg(t, 1)?,
                &["interface", "route", "arp", "dhcp", "protocols", "rip", "access-lists", "nat", "ospf", "eigrp", "bgp", "ssh"],
            )? {
                "interface" => match t.get(2) {
                    Some(x) if is_kw(x, "brief", 1) => Ok(show_ip_int_brief(net, dev)),
                    Some(_) => {
                        let name = t[2..].join("");
                        let i = d.iface_by_name(&name).ok_or_else(|| invalid_at(t[2], "Interfaccia inesistente: scrivi brief oppure il nome di un'interfaccia."))?;
                        Ok(show_ip_interface(net, dev, i))
                    }
                    None => Ok((0..d.interfaces.len()).map(|i| show_ip_interface(net, dev, i)).collect::<Vec<_>>().join("\n")),
                },
                "protocols" => Ok(show_ip_protocols(net, dev)),
                "rip" => Ok(show_rip_database(net, dev)),
                "access-lists" => show_acls(net, dev, t.get(2).copied()),
                "nat" => match pick(arg(t, 2)?, &["translations", "statistics"])? {
                    "translations" => Ok(show_nat_translations(net, dev)),
                    _ => Ok(show_nat_statistics(net, dev)),
                },
                "route" => {
                    if d.kind.is_l2() {
                        return Ok(format!("Default gateway is {}", d.gateway.map(|g| g.to_string()).unwrap_or("not set".into())));
                    }
                    let full = show_ip_route(net, dev);
                    let Some(x) = t.get(2) else { return Ok(full) };
                    let code = match pick(x, &["connected", "static", "rip"])? {
                        "connected" => ["C", "L"],
                        "static" => ["S", "S"],
                        _ => ["R", "R"],
                    };
                    let body: Vec<&str> = full.lines().filter(|l| code.iter().any(|c| l.starts_with(c))).collect();
                    Ok(body.join("\n"))
                }
                "arp" => Ok(show_arp(net, dev)),
                "dhcp" => match pick(arg(t, 2)?, &["binding", "pool"])? {
                    "binding" => Ok(show_dhcp_binding(net, dev)),
                    _ => Ok(show_dhcp_pool(net, dev)),
                },
                "ssh" => Ok("SSH Disabled - version 1.99\n% Le connessioni SSH non sono simulate in NPT easy.".into()),
                p => Ok(format!("% Il protocollo {} non è disponibile in NPT easy: c'è RIP (show ip protocols, show ip rip database).", p.to_uppercase())),
            },
            "cdp" => Ok(show_neighbors(net, dev)),
            _ => Err(INVALID.into()),
        }
    }

    /// `show running-config interface NOME`
    fn running_config_iface(&self, net: &Network, dev: DeviceId, i: usize) -> String {
        let full = self.running_config(net, dev);
        let head = format!("interface {}", net.devices[&dev].interfaces[i].name);
        let mut block = Vec::new();
        let mut inside = false;
        for l in full.lines() {
            if l == head {
                inside = true;
            } else if inside && !l.starts_with(' ') {
                break;
            }
            if inside {
                block.push(l);
            }
        }
        let body = block.join("\n");
        format!("Building configuration...\n\nCurrent configuration : {} bytes\n!\n{body}\nend", body.len() + 1)
    }

    fn running_config(&self, net: &Network, dev: DeviceId) -> String {
        let d = &net.devices[&dev];
        let mut s = String::from("Building configuration...\n\nCurrent configuration:\n!\n");
        let _ = writeln!(s, "hostname {}\n!", d.name);
        if let Some(sec) = &d.enable_secret {
            let _ = writeln!(s, "enable secret 5 {}\n!", simple_hash(sec));
        }
        if d.ipv6_routing {
            s.push_str("ipv6 unicast-routing\n!\n");
        }
        for (a, b) in &d.dhcp_excluded {
            let _ = writeln!(s, "ip dhcp excluded-address {a} {b}");
        }
        for p in &d.dhcp_pools {
            let _ = writeln!(s, "!\nip dhcp pool {}", p.name);
            if let Some(n) = p.network {
                let _ = writeln!(s, " network {} {}", n.network(), n.mask());
            }
            if let Some(r) = p.default_router {
                let _ = writeln!(s, " default-router {r}");
            }
            if let Some(r) = p.dns {
                let _ = writeln!(s, " dns-server {r}");
            }
        }
        if !d.dhcp_pools.is_empty() || !d.dhcp_excluded.is_empty() {
            s.push_str("!\n");
        }
        if d.kind.is_l2() {
            for (id, name) in &d.vlans {
                if *id != 1 {
                    let _ = writeln!(s, "vlan {id}\n name {name}\n!");
                }
            }
        }
        for ifc in &d.interfaces {
            let _ = writeln!(s, "interface {}", ifc.name);
            if !ifc.description.is_empty() {
                let _ = writeln!(s, " description {}", ifc.description);
            }
            if let IfaceKind::Sub { vlan, .. } = ifc.kind {
                if vlan != 0 {
                    let native = if ifc.native { " native" } else { "" };
                    let _ = writeln!(s, " encapsulation dot1Q {vlan}{native}");
                }
            }
            if d.kind.is_l2() && ifc.is_physical() {
                let sp = &ifc.switchport;
                match sp.mode {
                    PortMode::Access => {
                        if sp.access_vlan != 1 {
                            let _ = writeln!(s, " switchport access vlan {}", sp.access_vlan);
                        }
                        s.push_str(" switchport mode access\n");
                    }
                    PortMode::Trunk => {
                        if sp.native_vlan != 1 {
                            let _ = writeln!(s, " switchport trunk native vlan {}", sp.native_vlan);
                        }
                        if let Some(a) = &sp.allowed {
                            let _ = writeln!(s, " switchport trunk allowed vlan {}", format_vlan_list(a));
                        }
                        s.push_str(" switchport mode trunk\n");
                    }
                }
            }
            if ifc.dhcp_client {
                s.push_str(" ip address dhcp\n");
            } else if let Some(ip) = ifc.ip {
                let _ = writeln!(s, " ip address {} {}", ip.addr, ip.mask());
            } else if !d.kind.is_l2() || !ifc.is_physical() {
                s.push_str(" no ip address\n");
            }
            if let Some(h) = ifc.helper {
                let _ = writeln!(s, " ip helper-address {h}");
            }
            if let Some(a) = &ifc.acl_in {
                let _ = writeln!(s, " ip access-group {a} in");
            }
            if let Some(a) = &ifc.acl_out {
                let _ = writeln!(s, " ip access-group {a} out");
            }
            match ifc.nat {
                NatSide::Inside => s.push_str(" ip nat inside\n"),
                NatSide::Outside => s.push_str(" ip nat outside\n"),
                NatSide::None => {}
            }
            if let Some(ll) = ifc.ipv6_ll {
                let _ = writeln!(s, " ipv6 address {} link-local", up6(ll));
            }
            if ifc.ipv6_autoconfig {
                s.push_str(" ipv6 address autoconfig\n");
            } else {
                for c in &ifc.ipv6 {
                    let _ = writeln!(s, " ipv6 address {}/{}", up6(c.addr), c.prefix);
                }
            }
            if ifc.ipv6_enabled {
                s.push_str(" ipv6 enable\n");
            }
            if ifc.is_serial() && !d.kind.is_l2() {
                s.push_str(" clock rate 2000000\n");
            }
            if !ifc.enabled {
                s.push_str(" shutdown\n");
            }
            s.push_str("!\n");
        }
        if let Some(rip) = &d.rip {
            s.push_str("router rip\n");
            if let Some(v) = rip.version {
                let _ = writeln!(s, " version {v}");
            }
            for p in &rip.passive {
                let _ = writeln!(s, " passive-interface {p}");
            }
            for n in &rip.networks {
                let _ = writeln!(s, " network {n}");
            }
            if rip.default_originate {
                s.push_str(" default-information originate\n");
            }
            if rip.redistribute_static {
                s.push_str(" redistribute static\n");
            }
            if rip.redistribute_connected {
                s.push_str(" redistribute connected\n");
            }
            if !rip.auto_summary {
                s.push_str(" no auto-summary\n");
            }
            s.push_str("!\n");
        }
        for p in &d.nat.pools {
            let mask = Ipv4Cidr::new(p.start, p.prefix).mask();
            let _ = writeln!(s, "ip nat pool {} {} {} netmask {mask}", p.name, p.start, p.end);
        }
        for r in &d.nat.rules {
            let target = match &r.target {
                NatTarget::Pool(p) => format!("pool {p}"),
                NatTarget::Interface(i) => format!("interface {i}"),
            };
            let _ = writeln!(s, "ip nat inside source list {} {target}{}", r.acl, if r.overload { " overload" } else { "" });
        }
        for st in &d.nat.statics {
            let _ = writeln!(s, "ip nat inside source static {} {}", st.local, st.global);
        }
        if d.kind.is_l2() {
            if let Some(g) = d.gateway {
                let _ = writeln!(s, "ip default-gateway {g}\n!");
            }
        }
        for r in &d.static_routes {
            let _ = writeln!(s, "ip route {} {} {}", r.network.network(), r.network.mask(), r.next_hop);
        }
        if !d.static_routes.is_empty() {
            s.push_str("!\n");
        }
        for r in &d.ipv6_routes {
            let _ = writeln!(s, "ipv6 route {}", route6_text(r));
        }
        for (name, acl) in &d.acls {
            if numbered_kind(name).is_some() {
                for r in &acl.rules {
                    let _ = writeln!(s, "access-list {name} {}", r.text(acl.extended));
                }
            } else {
                let _ = writeln!(s, "ip access-list {} {name}", if acl.extended { "extended" } else { "standard" });
                for (i, r) in acl.rules.iter().enumerate() {
                    let _ = writeln!(s, " {} {}", acl.seq(i), r.text(acl.extended));
                }
            }
        }
        if !d.acls.is_empty() {
            s.push_str("!\n");
        }
        if let Some(b) = &d.banner {
            let _ = writeln!(s, "banner motd ^C{b}^C\n!");
        }
        s.push_str("line con 0\n!\nline vty 0 4\n login\n!\nend");
        s
    }

    // ------------------------------------------------------------------
    // Configurazione globale
    // ------------------------------------------------------------------

    fn config_cmd(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        let (neg, t) = match pick(t[0], &["no"]) {
            Ok(_) if t[0].len() >= 2 && t.len() > 1 => (true, &t[1..]),
            _ => (false, t),
        };
        let cmds = [
            "hostname", "interface", "ip", "ipv6", "vlan", "enable", "banner", "service", "line", "username", "router", "access-list",
            "spanning-tree", "cdp", "aaa", "boot", "clock", "config-register", "crypto", "license", "logging", "login", "mac-address-table",
            "ntp", "privilege", "security", "secure", "snmp-server", "tacacs-server", "radius-server", "vtp",
        ];
        let is_l2 = net.devices[&dev].kind.is_l2();
        match pick(t[0], &cmds)? {
            "hostname" => {
                if neg {
                    let kind = net.devices[&dev].kind;
                    net.devices.get_mut(&dev).unwrap().name = String::new();
                    let name = net.unique_name(kind);
                    net.devices.get_mut(&dev).unwrap().name = name;
                    return Ok(String::new());
                }
                let name = arg(t, 1)?;
                if net.devices.values().any(|d| d.id != dev && d.name.eq_ignore_ascii_case(name)) {
                    return Err(format!("% Il nome {name} è già usato da un altro dispositivo"));
                }
                net.devices.get_mut(&dev).unwrap().name = name.to_string();
                Ok(String::new())
            }
            "interface" => {
                if neg {
                    let name = t[1..].join("");
                    let full = expand_iface_name(&name).unwrap_or(name);
                    let d = net.devices.get_mut(&dev).unwrap();
                    let i = d.iface_by_name(&full).ok_or("% Invalid interface")?;
                    if d.interfaces[i].is_physical() {
                        return Err("% Non si può rimuovere un'interfaccia fisica".into());
                    }
                    d.remove_logical_iface(i);
                    // Gli indici delle interfacce sono cambiati: si esce dalla configurazione d'interfaccia.
                    if matches!(self.mode, CliMode::Iface(_)) {
                        self.mode = CliMode::Config;
                    }
                    net.invalidate_routing();
                    return Ok(String::new());
                }
                let rest = &t[1..];
                if rest.is_empty() {
                    return Err(INCOMPLETE.into());
                }
                let ifs = if pick(rest[0], &["range"]).is_ok() && rest[0].len() >= 2 {
                    parse_range(net, dev, &rest[1..].join(" "))?
                } else {
                    let i = self.resolve_iface(net, dev, &rest.join("")).map_err(|e| {
                        if e == "% Invalid interface" {
                            invalid_at(rest[0], "Interfaccia inesistente su questo dispositivo: digita interface ? per l'elenco.")
                        } else {
                            e
                        }
                    })?;
                    vec![i]
                };
                self.mode = CliMode::Iface(ifs);
                Ok(String::new())
            }
            "ip" => self.ip_global(net, dev, &t[1..], neg),
            "vlan" => {
                if !is_l2 {
                    return Err(invalid_at(t[0], "Le VLAN si creano sugli switch. Sul router si usano le sottointerfacce: interface g0/0.10 e encapsulation dot1Q 10"));
                }
                let ids = parse_vlan_list(arg(t, 1)?).map_err(|e| format!("% {e}"))?;
                let d = net.devices.get_mut(&dev).unwrap();
                if neg {
                    if ids.contains(&1) {
                        return Err("% La VLAN 1 non può essere eliminata".into());
                    }
                    for v in ids {
                        d.vlans.remove(&v);
                    }
                    return Ok(String::new());
                }
                for v in &ids {
                    d.vlans.entry(*v).or_insert_with(|| format!("VLAN{v:04}"));
                }
                self.mode = CliMode::Vlan(ids);
                Ok(String::new())
            }
            "enable" => {
                pick(arg(t, 1)?, &["secret", "password"])?;
                let d = net.devices.get_mut(&dev).unwrap();
                if neg {
                    d.enable_secret = None;
                } else {
                    // `enable secret 5 <hash>` non è supportato: si usa il testo in chiaro.
                    let pw = t.last().filter(|_| t.len() >= 3).ok_or(INCOMPLETE)?;
                    d.enable_secret = Some(pw.to_string());
                }
                Ok(String::new())
            }
            "banner" => {
                let d = net.devices.get_mut(&dev).unwrap();
                if neg {
                    d.banner = None;
                    return Ok(String::new());
                }
                pick(arg(t, 1)?, &["motd"])?;
                let text = t[2..].join(" ");
                // Il delimitatore è il primo carattere, oppure "^C" come lo scrive show running-config.
                let (delim, body): (String, &str) = if let Some(rest) = text.strip_prefix("^C") {
                    ("^C".into(), rest)
                } else {
                    let c = text.chars().next().ok_or(INCOMPLETE)?;
                    (c.to_string(), &text[c.len_utf8()..])
                };
                let inner = body.split(delim.as_str()).next().unwrap_or("").trim().to_string();
                d.banner = Some(inner);
                Ok(String::new())
            }
            "line" => {
                self.mode = CliMode::Line;
                Ok(String::new())
            }
            // Comandi accettati ma non ancora simulati.
            "service" | "username" | "spanning-tree" | "cdp" | "aaa" | "boot" | "clock" | "config-register" | "crypto" | "license"
            | "logging" | "login" | "mac-address-table" | "ntp" | "privilege" | "security" | "secure" | "snmp-server" | "tacacs-server"
            | "radius-server" | "vtp" => Ok(String::new()),
            "router" => {
                if !net.devices[&dev].kind.is_router() {
                    return Err(invalid_at(t[0], "Il routing dinamico si configura sui router."));
                }
                match pick(arg(t, 1)?, &["rip", "ospf", "eigrp", "bgp"])? {
                    "rip" => {
                        let d = net.devices.get_mut(&dev).unwrap();
                        if neg {
                            d.rip = None;
                            return Ok(String::new());
                        }
                        if d.rip.is_none() {
                            d.rip = Some(RipConfig::default());
                        }
                        self.mode = CliMode::Router;
                        Ok(String::new())
                    }
                    p => Ok(format!("% Il protocollo {p} non è ancora disponibile in NPT easy: usa router rip")),
                }
            }
            "access-list" => {
                if !net.devices[&dev].kind.is_router() {
                    return Err(invalid_at(t[0], "Le ACL si configurano sui router."));
                }
                let name_tok = t.get(1).copied().ok_or_else(|| {
                    format!("{INCOMPLETE}\n% Scrivi il numero dell'ACL: 1-99 standard (solo origine), 100-199 estesa. Esempio: access-list 110 deny ip ORIGINE DESTINAZIONE")
                })?;
                let name = name_tok.to_string();
                let extended = numbered_kind(&name).ok_or_else(|| {
                    invalid_at(
                        name_tok,
                        "Numero di ACL non valido: 1-99 o 1300-1999 per le standard, 100-199 o 2000-2699 per le estese.\n  Le ACL con nome si creano con: ip access-list standard|extended NOME",
                    )
                })?;
                let d = net.devices.get_mut(&dev).unwrap();
                if neg {
                    d.acls.remove(&name);
                    d.state.acl_hits.retain(|(n, _), _| *n != name);
                    return Ok(String::new());
                }
                if t.len() == 2 {
                    return Err(format!("{INCOMPLETE}\n% Dopo il numero scrivi permit, deny o remark (access-list {name} ? mostra le opzioni)."));
                }
                if d.acls.get(&name).is_some_and(|a| a.extended != extended) {
                    return Err(format!("% L'ACL {name} esiste già con un altro tipo"));
                }
                let (rule, warn) = parse_rule_warn(extended, &t[2..])?;
                d.acls.entry(name).or_insert_with(|| Acl { extended, rules: vec![] }).insert(None, rule)?;
                Ok(warn.join("\n"))
            }
            "ipv6" => {
                let kind = net.devices[&dev].kind;
                let d = net.devices.get_mut(&dev).unwrap();
                match pick(arg(t, 1)?, &["unicast-routing", "route"])? {
                    "unicast-routing" => {
                        if !kind.is_router() {
                            return Err(INVALID.into());
                        }
                        d.ipv6_routing = !neg;
                        Ok(String::new())
                    }
                    _ => {
                        if !kind.is_router() {
                            return Err(INVALID.into());
                        }
                        let network: Ipv6Cidr = arg(t, 2)?.parse().map_err(|e| format!("% {e}"))?;
                        let network = network.as_network();
                        let mut iface = None;
                        let mut next_hop = None;
                        for tok in &t[3..] {
                            if let Ok(ip) = tok.parse::<Ipv6Addr>() {
                                next_hop = Some(ip);
                            } else {
                                let i = d.iface_by_name(tok).ok_or("% Invalid interface")?;
                                iface = Some(d.interfaces[i].name.clone());
                            }
                        }
                        if neg {
                            d.ipv6_routes.retain(|r| r.network != network);
                            return Ok(String::new());
                        }
                        if next_hop.is_none() && iface.is_none() {
                            return Err(INCOMPLETE.into());
                        }
                        if next_hop.is_some_and(is_link_local6) && iface.is_none() {
                            return Err("% Con un next hop link-local indica anche l'interfaccia (ipv6 route ::/0 g0/0 FE80::1)".into());
                        }
                        let r = StaticRoute6 { network, next_hop, iface };
                        if !d.ipv6_routes.contains(&r) {
                            d.ipv6_routes.push(r);
                        }
                        Ok(String::new())
                    }
                }
            }
            _ => Err(INVALID.into()),
        }
    }

    /// Trova (o crea, per sottointerfacce e SVI) l'interfaccia indicata.
    fn resolve_iface(&self, net: &mut Network, dev: DeviceId, name: &str) -> Result<usize, String> {
        let full = expand_iface_name(name).ok_or("% Invalid interface")?;
        if let Some(i) = net.devices[&dev].iface_by_name(&full) {
            return Ok(i);
        }
        let kind = net.devices[&dev].kind;
        if let Some(v) = full.strip_prefix("Vlan") {
            if kind != crate::DeviceKind::Switch {
                return Err("% Invalid interface".into());
            }
            let vlan: u16 = v.parse().ok().filter(|v| (1..=4094).contains(v)).ok_or("% VLAN non valida (1-4094)")?;
            let mac = net.alloc_mac();
            return Ok(net.devices.get_mut(&dev).unwrap().ensure_svi(vlan, mac));
        }
        if let Some((parent, num)) = full.rsplit_once('.') {
            if !kind.is_router() {
                return Err("% Le sottointerfacce esistono solo sui router".into());
            }
            let d = net.devices.get_mut(&dev).unwrap();
            let p = d.iface_by_name(parent).ok_or("% Invalid interface")?;
            if !d.interfaces[p].is_physical() || d.interfaces[p].is_serial() {
                return Err("% Una sottointerfaccia si crea solo su una porta Ethernet fisica (es. g0/0.10)".into());
            }
            let n: u32 = num.parse().map_err(|_| "% Invalid interface")?;
            return Ok(d.ensure_subinterface(p, n));
        }
        Err("% Invalid interface".into())
    }

    fn ip_global(&mut self, net: &mut Network, dev: DeviceId, t: &[&str], neg: bool) -> Res {
        let kind = net.devices[&dev].kind;
        // Comandi d'interfaccia scritti in configurazione globale: errore con spiegazione.
        if let Some(x) = t.first().filter(|_| !matches!(self.mode, CliMode::Iface(_))) {
            for kw in ["address", "access-group", "helper-address"] {
                if is_kw(x, kw, 3) {
                    return Err(invalid_at(
                        x,
                        &format!("ip {kw} si configura dentro l'interfaccia: prima interface NOME (es. interface g0/0), poi ip {kw} …"),
                    ));
                }
            }
        }
        let sub = pick(
            arg(t, 0)?,
            &[
                "route",
                "default-gateway",
                "dhcp",
                "routing",
                "domain-lookup",
                "domain-name",
                "name-server",
                "ssh",
                "http",
                "nat",
                "access-list",
                "host",
                "classless",
                "cef",
                "default-network",
                "forward-protocol",
                "ftp",
                "local",
                "tcp",
                "subnet-zero",
                "source-route",
            ],
        )?;
        if matches!(sub, "nat" | "access-list" | "dhcp" | "route") && !kind.is_router() {
            return Err(invalid_at(t[0], if sub == "route" { "Sullo switch si usa ip default-gateway IP." } else { "Questo comando si usa sui router." }));
        }
        if sub == "nat" {
            return self.ip_nat(net, dev, &t[1..], neg);
        }
        let d = net.devices.get_mut(&dev).unwrap();
        match sub {
            "access-list" => {
                let extended = match pick(arg(t, 1)?, &["standard", "extended"])? {
                    "standard" => false,
                    _ => true,
                };
                let name = arg(t, 2)?.to_string();
                if neg {
                    d.acls.remove(&name);
                    d.state.acl_hits.retain(|(n, _), _| *n != name);
                    return Ok(String::new());
                }
                if numbered_kind(&name).is_some_and(|e| e != extended) || (name.parse::<u32>().is_ok() && numbered_kind(&name).is_none()) {
                    return Err(format!("% Il numero {name} non è valido per un'ACL {}", if extended { "estesa (100-199, 2000-2699)" } else { "standard (1-99, 1300-1999)" }));
                }
                if let Some(existing) = d.acls.get(&name) {
                    if existing.extended != extended {
                        return Err(format!("% L'ACL {name} esiste già con un altro tipo"));
                    }
                }
                d.acls.entry(name.clone()).or_insert_with(|| Acl { extended, rules: vec![] });
                self.mode = CliMode::Acl { name, extended };
                Ok(String::new())
            }
            "route" => {
                let net_ip = parse_ip(arg(t, 1)?)?;
                let prefix = parse_mask(arg(t, 2)?)?;
                let network = Ipv4Cidr::new(net_ip, prefix).as_network();
                if neg {
                    d.static_routes.retain(|r| r.network != network || t.get(3).is_some_and(|nh| r.next_hop.to_string() != *nh));
                    return Ok(String::new());
                }
                let nh_tok = arg(t, 3)?;
                let next_hop = match nh_tok.parse::<Ipv4Addr>() {
                    Ok(ip) => ip,
                    Err(_) => return Err("% Indica il next hop come indirizzo IP (es. ip route 10.0.0.0 255.0.0.0 192.168.1.2)".into()),
                };
                let r = StaticRoute { network, next_hop };
                if !d.static_routes.contains(&r) {
                    d.static_routes.push(r);
                }
                Ok(String::new())
            }
            "default-gateway" => {
                if !kind.is_l2() {
                    return Err(invalid_at(t[0], "Sul router la rotta di default si scrive: ip route 0.0.0.0 0.0.0.0 NEXT-HOP"));
                }
                d.gateway = if neg { None } else { Some(parse_ip(arg(t, 1)?)?) };
                Ok(String::new())
            }
            "name-server" => {
                d.dns_server = if neg { None } else { Some(parse_ip(arg(t, 1)?)?) };
                Ok(String::new())
            }
            "dhcp" => {
                match pick(arg(t, 1)?, &["pool", "excluded-address"])? {
                    "pool" => {
                        let name = arg(t, 2)?.to_string();
                        if neg {
                            d.dhcp_pools.retain(|p| p.name != name);
                            return Ok(String::new());
                        }
                        if !d.dhcp_pools.iter().any(|p| p.name == name) {
                            d.dhcp_pools.push(DhcpPool::new(&name));
                        }
                        self.mode = CliMode::DhcpPool(name);
                        Ok(String::new())
                    }
                    _ => {
                        let a = parse_ip(arg(t, 2)?)?;
                        let b = match t.get(3) {
                            Some(x) => parse_ip(x)?,
                            None => a,
                        };
                        if neg {
                            d.dhcp_excluded.retain(|r| *r != (a, b));
                        } else if !d.dhcp_excluded.contains(&(a, b)) {
                            d.dhcp_excluded.push((a, b));
                        }
                        Ok(String::new())
                    }
                }
            }
            _ => Ok(String::new()),
        }
    }

    // ------------------------------------------------------------------
    // Configurazione interfaccia
    // ------------------------------------------------------------------

    fn iface_cmd(&mut self, net: &mut Network, dev: DeviceId, ifs: Vec<usize>, t: &[&str]) -> Res {
        let (neg, t) = match pick(t[0], &["no"]) {
            Ok(_) if t[0].len() >= 2 && t.len() > 1 => (true, &t[1..]),
            Ok(_) if t[0].len() >= 2 => return Err(INCOMPLETE.into()),
            _ => (false, t),
        };
        let kind = net.devices[&dev].kind;
        let cmd = pick(
            t[0],
            &[
                "shutdown", "ip", "ipv6", "description", "switchport", "encapsulation", "speed", "duplex", "spanning-tree", "cdp", "mdix",
                "clock", "bandwidth", "arp", "delay", "mac-address", "mtu", "standby", "keepalive", "hold-queue", "tx-ring-limit",
                "service-policy", "fair-queue", "custom-queue-list", "priority-group", "pppoe", "crypto", "zone-member", "frame-relay", "ppp",
                "tunnel", "channel-group", "channel-protocol", "storm-control", "power", "negotiation", "load-interval", "media-type",
            ],
        )?;
        let mut out = String::new();
        let mut dhcp_ifaces = Vec::new();
        let mut auto6 = Vec::new();
        for &i in &ifs {
            let d = net.devices.get_mut(&dev).unwrap();
            let is_phys = d.interfaces[i].is_physical();
            let is_sub = matches!(d.interfaces[i].kind, IfaceKind::Sub { .. });
            match cmd {
                "shutdown" => d.interfaces[i].enabled = neg,
                "description" => d.interfaces[i].description = if neg { String::new() } else { t[1..].join(" ") },
                "ip" => {
                    if kind.is_l2() && is_phys {
                        return Err(invalid_at(
                            t[0],
                            "Le porte dello switch lavorano a livello 2: l'indirizzo IP di gestione va sull'interfaccia Vlan1 (interface vlan 1).",
                        ));
                    }
                    let ip_sub = [
                        "address", "helper-address", "access-group", "nat", "proxy-arp", "mtu", "ospf", "split-horizon", "summary-address",
                        "hello-interval", "inspect", "ips", "virtual-reassembly", "redirects", "unreachables", "directed-broadcast", "tcp",
                        "rip", "dhcp", "route-cache", "mask-reply", "verify",
                    ];
                    match pick(arg(t, 1)?, &ip_sub)? {
                        "access-group" => {
                            if !kind.is_router() {
                                return Err(invalid_at(t[1], "Le ACL si applicano alle interfacce dei router."));
                            }
                            if neg && t.len() <= 2 {
                                d.interfaces[i].acl_in = None;
                                d.interfaces[i].acl_out = None;
                                continue;
                            }
                            let name = t.get(2).copied().ok_or_else(|| {
                                format!("{INCOMPLETE}\n% Scrivi il numero o il nome dell'ACL e la direzione: ip access-group 110 in (oppure out)")
                            })?;
                            let dir = match t.get(3) {
                                Some(x) => pick(x, &["in", "out"]).map_err(|_| invalid_at(x, "La direzione è in (pacchetti che entrano) oppure out (pacchetti che escono)."))?,
                                None => "in",
                            };
                            if !neg && !d.acls.contains_key(name) && !out.contains(name) {
                                out = format!("% Attenzione: l'ACL {name} non esiste ancora. Finché non la crei, l'interfaccia lascia passare tutto.");
                            }
                            let slot = if dir == "in" { &mut d.interfaces[i].acl_in } else { &mut d.interfaces[i].acl_out };
                            *slot = if neg { None } else { Some(name.to_string()) };
                        }
                        "nat" => {
                            if !kind.is_router() {
                                return Err(invalid_at(t[1], "Il NAT si configura sui router."));
                            }
                            d.interfaces[i].nat = match (neg, pick(arg(t, 2)?, &["inside", "outside"])?) {
                                (true, _) => NatSide::None,
                                (false, "inside") => NatSide::Inside,
                                _ => NatSide::Outside,
                            };
                        }
                        "address" if neg => {
                            d.interfaces[i].ip = None;
                            d.interfaces[i].dhcp_client = false;
                        }
                        "address" => {
                            let a = arg(t, 2)?;
                            if pick(a, &["dhcp"]).is_ok() && !a.contains('.') {
                                dhcp_ifaces.push(i);
                                continue;
                            }
                            let cidr = Ipv4Cidr::new(parse_ip(a)?, parse_mask(arg(t, 3)?)?);
                            validate_host_ip(cidr).map_err(|e| format!("% {e}"))?;
                            for (j, other) in d.interfaces.iter().enumerate() {
                                if let Some(o) = other.ip {
                                    if j != i && (o.contains(cidr.addr) || cidr.contains(o.addr)) {
                                        return Err(format!("% {} overlaps with {}", cidr.as_network(), other.name));
                                    }
                                }
                            }
                            d.interfaces[i].ip = Some(cidr);
                            d.interfaces[i].dhcp_client = false;
                        }
                        "helper-address" => d.interfaces[i].helper = if neg { None } else { Some(parse_ip(arg(t, 2)?)?) },
                        _ => {} // proxy-arp, mtu, ospf, ...: accettati
                    }
                }
                "ipv6" => {
                    if kind.is_l2() && is_phys {
                        return Err(invalid_at(t[0], "Le porte dello switch lavorano a livello 2: gli indirizzi vanno sull'interfaccia Vlan1."));
                    }
                    let ifc = &mut d.interfaces[i];
                    match pick(arg(t, 1)?, &["address", "enable", "nd", "rip", "ospf"])? {
                        "enable" => ifc.ipv6_enabled = !neg,
                        "address" if neg => {
                            match t.get(2) {
                                Some(x) if x.to_ascii_lowercase().starts_with("auto") => {}
                                Some(x) => {
                                    let c: Ipv6Cidr = x.parse().map_err(|e| format!("% {e}"))?;
                                    ifc.ipv6.retain(|a| a.addr != c.addr);
                                }
                                None => {
                                    ifc.ipv6.clear();
                                    ifc.ipv6_ll = None;
                                }
                            }
                            ifc.ipv6_autoconfig = false;
                        }
                        "address" => {
                            let a = arg(t, 2)?;
                            if pick(a, &["autoconfig"]).is_ok() && !a.contains(':') {
                                auto6.push(i);
                                continue;
                            }
                            let opt = t.get(3).map(|x| pick(x, &["eui-64", "link-local", "anycast"])).transpose()?;
                            if opt == Some("link-local") {
                                let ll: Ipv6Addr = a.parse().map_err(|_| format!("% Invalid IPv6 address: {a}"))?;
                                if !is_link_local6(ll) {
                                    return Err("% Un indirizzo link-local deve iniziare con FE80::".into());
                                }
                                ifc.ipv6_ll = Some(ll);
                                continue;
                            }
                            let eui = if opt == Some("eui-64") { Some(ifc.mac) } else { None };
                            let c = parse_ipv6_cidr(a, eui).map_err(|e| format!("% {e}"))?;
                            if is_link_local6(c.addr) {
                                return Err("% Per un link-local usa: ipv6 address FE80::1 link-local".into());
                            }
                            for (j, other) in d.interfaces.iter().enumerate() {
                                if j != i && other.ipv6.iter().any(|o| o.as_network() == c.as_network()) {
                                    return Err(format!("% {} overlaps with {}", c.as_network(), other.name));
                                }
                            }
                            let ifc = &mut d.interfaces[i];
                            if !ifc.ipv6.contains(&c) {
                                ifc.ipv6.push(c);
                            }
                            ifc.ipv6_autoconfig = false;
                        }
                        _ => {}
                    }
                }
                "clock" => {
                    if !d.interfaces[i].is_serial() {
                        return Err("% Il clock rate si imposta solo sulle interfacce seriali".into());
                    }
                }
                "encapsulation" if d.interfaces[i].is_serial() => {
                    pick(arg(t, 1)?, &["hdlc", "ppp"])?;
                }
                "encapsulation" => {
                    if !is_sub {
                        return Err("% Configura l'incapsulamento su una sottointerfaccia (es. interface g0/0.10)".into());
                    }
                    pick(arg(t, 1)?, &["dot1q"])?;
                    let v = if neg { 0 } else { vlan_id(arg(t, 2)?)? };
                    let native = !neg && t.get(3).is_some_and(|x| pick(x, &["native"]).is_ok());
                    d.interfaces[i].native = native;
                    if let IfaceKind::Sub { parent, .. } = d.interfaces[i].kind {
                        d.interfaces[i].kind = IfaceKind::Sub { parent, vlan: if neg { 0 } else { v } };
                    }
                }
                "switchport" => {
                    if !kind.is_l2() || !is_phys {
                        return Err(invalid_at(
                            t[0],
                            if kind.is_l2() { "switchport si usa sulle porte fisiche dello switch, non sulle interfacce Vlan." } else { "switchport si usa sulle porte degli switch. Sul router per le VLAN usa le sottointerfacce (interface g0/0.10, encapsulation dot1Q 10)." },
                        ));
                    }
                    let sp = &mut d.interfaces[i].switchport;
                    match pick(arg(t, 1)?, &["mode", "access", "trunk", "nonegotiate", "port-security", "voice", "protected", "host", "priority", "block"])? {
                        "host" => sp.mode = PortMode::Access,
                        "mode" => {
                            sp.mode = match pick(arg(t, 2)?, &["access", "trunk", "dynamic"])? {
                                "trunk" if !neg => PortMode::Trunk,
                                _ => PortMode::Access,
                            }
                        }
                        "access" => {
                            pick(arg(t, 2)?, &["vlan"])?;
                            if neg {
                                sp.access_vlan = 1;
                            } else {
                                let v: u16 = arg(t, 3)?.parse().map_err(|_| INVALID)?;
                                if !(1..=4094).contains(&v) {
                                    return Err(INVALID.into());
                                }
                                sp.access_vlan = v;
                                if !d.vlans.contains_key(&v) {
                                    d.vlans.insert(v, format!("VLAN{v:04}"));
                                    out = format!("% Access VLAN does not exist. Creating vlan {v}");
                                }
                            }
                        }
                        "trunk" => match pick(arg(t, 2)?, &["native", "allowed", "encapsulation"])? {
                            "native" => {
                                if !neg {
                                    pick(arg(t, 3)?, &["vlan"])?;
                                }
                                sp.native_vlan = if neg { 1 } else { vlan_id(arg(t, 4)?)? };
                            }
                            "allowed" => {
                                if neg {
                                    sp.allowed = None;
                                } else {
                                    let spec_raw = arg(t, 4)?;
                                    let spec = spec_raw.to_ascii_lowercase();
                                    let spec = spec.as_str();
                                    match spec {
                                        "all" => sp.allowed = None,
                                        "none" => sp.allowed = Some(vec![]),
                                        "add" | "remove" | "except" => {
                                            let list = parse_vlan_list(arg(t, 5)?).map_err(|e| format!("% {e}"))?;
                                            let mut cur = sp.allowed.clone().unwrap_or_else(|| (1..=4094).collect());
                                            match spec {
                                                "add" => cur.extend(list),
                                                "remove" => cur.retain(|v| !list.contains(v)),
                                                _ => cur = (1..=4094).filter(|v| !list.contains(v)).collect(),
                                            }
                                            cur.sort_unstable();
                                            cur.dedup();
                                            sp.allowed = if cur.len() == 4094 { None } else { Some(cur) };
                                        }
                                        _ => sp.allowed = Some(parse_vlan_list(spec_raw).map_err(|e| format!("% {e}"))?),
                                    }
                                }
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
                _ => {} // speed, duplex, ...: accettati
            }
        }
        for i in auto6 {
            net.ipv6_autoconfig(dev, i);
            net.run_until_idle(REALTIME_MAX_TICKS);
            let got: Vec<String> = net.devices[&dev].interfaces[i].ipv6.iter().map(|c| up6(c.addr)).collect();
            out = if got.is_empty() { "% Nessun Router Advertisement ricevuto".into() } else { format!("%IPV6: indirizzo automatico {}", got.join(", ")) };
        }
        for i in dhcp_ifaces {
            net.dhcp_request(dev, i);
            net.run_until_idle(REALTIME_MAX_TICKS);
            let ip = net.devices[&dev].interfaces[i].ip;
            out = match ip {
                Some(c) if !c.addr.is_link_local() => format!("%DHCP-6-ADDRESS_ASSIGN: assegnato {} con maschera {}", c.addr, c.mask()),
                _ => "% Nessuna risposta dal server DHCP".into(),
            };
        }
        Ok(out)
    }

    fn router_cmd(&mut self, net: &mut Network, dev: DeviceId, t: &[&str]) -> Res {
        let (neg, t) = match pick(t[0], &["no"]) {
            Ok(_) if t[0].len() >= 2 && t.len() > 1 => (true, &t[1..]),
            _ => (false, t),
        };
        let cmd = pick(
            t[0],
            &["version", "network", "passive-interface", "auto-summary", "redistribute", "default-information", "distance", "timers", "maximum-paths"],
        )?;
        let d = net.devices.get_mut(&dev).unwrap();
        let ifnames: Vec<String> = d.interfaces.iter().map(|i| i.name.clone()).collect();
        let full_name = |x: &str| {
            let full = expand_iface_name(x).unwrap_or(x.to_string()).to_ascii_lowercase();
            ifnames.iter().find(|n| n.to_ascii_lowercase() == full).cloned()
        };
        let rip = d.rip.get_or_insert_with(RipConfig::default);
        match cmd {
            "version" => {
                rip.version = if neg {
                    None
                } else {
                    match arg(t, 1)? {
                        "1" => Some(1),
                        "2" => Some(2),
                        _ => return Err(INVALID.into()),
                    }
                }
            }
            "network" => {
                let ip = parse_ip(arg(t, 1)?)?;
                let net_addr = classful_network(ip).addr;
                if neg {
                    rip.networks.retain(|n| *n != net_addr);
                } else if !rip.networks.contains(&net_addr) {
                    rip.networks.push(net_addr);
                }
            }
            "passive-interface" => {
                let name = full_name(&t[1..].join("")).ok_or("% Invalid interface")?;
                rip.passive.retain(|p| *p != name);
                if !neg {
                    rip.passive.push(name);
                }
            }
            "auto-summary" => rip.auto_summary = !neg,
            "redistribute" => {
                match pick(arg(t, 1)?, &["static", "connected"])? {
                    "static" => rip.redistribute_static = !neg,
                    _ => rip.redistribute_connected = !neg,
                }
            }
            "default-information" => {
                pick(arg(t, 1)?, &["originate"])?;
                rip.default_originate = !neg;
            }
            _ => {}
        }
        Ok(String::new())
    }

    fn acl_cmd(&mut self, net: &mut Network, dev: DeviceId, name: &str, extended: bool, t: &[&str]) -> Res {
        let d = net.devices.get_mut(&dev).unwrap();
        let acl = d.acls.entry(name.to_string()).or_insert_with(|| Acl { extended, rules: vec![] });
        // "no 20" elimina la regola con quel numero di sequenza; "no permit ..." quella uguale.
        if t[0].eq_ignore_ascii_case("no") {
            if let Ok(seq) = arg(t, 1)?.parse::<u32>() {
                if !acl.remove_seq(seq) {
                    return Err(format!("% Nessuna regola con numero di sequenza {seq}"));
                }
                d.state.acl_hits.retain(|(n, s), _| !(n == name && *s == seq as usize));
                return Ok(String::new());
            }
            let rule = parse_rule(extended, &t[1..])?;
            let before = acl.rules.len();
            acl.rules.retain(|r| AclRule { seq: 0, ..r.clone() } != rule);
            return if acl.rules.len() == before { Err("% Regola inesistente".into()) } else { Ok(String::new()) };
        }
        // Numero di sequenza iniziale facoltativo: "10 permit ...".
        let (seq, t) = match t[0].parse::<u32>() {
            Ok(n) => (Some(n), &t[1..]),
            Err(_) => (None, t),
        };
        if t.is_empty() {
            return Err(INCOMPLETE.into());
        }
        let (rule, warn) = parse_rule_warn(extended, t)?;
        acl.insert(seq, rule)?;
        Ok(warn.join("\n"))
    }

    /// `ip nat pool ...`, `ip nat inside source ...`
    fn ip_nat(&mut self, net: &mut Network, dev: DeviceId, t: &[&str], neg: bool) -> Res {
        let d = net.devices.get_mut(&dev).unwrap();
        match pick(arg(t, 0)?, &["pool", "inside", "outside"])? {
            "pool" => {
                let name = arg(t, 1)?.to_string();
                if neg {
                    d.nat.pools.retain(|p| p.name != name);
                    return Ok(String::new());
                }
                let start = parse_ip(arg(t, 2)?)?;
                let end = parse_ip(arg(t, 3)?)?;
                let prefix = match pick(arg(t, 4)?, &["netmask", "prefix-length"])? {
                    "netmask" => parse_mask(arg(t, 5)?)?,
                    _ => arg(t, 5)?.parse::<u8>().ok().filter(|p| *p <= 32).ok_or(INVALID)?,
                };
                if u32::from(start) > u32::from(end) {
                    return Err("% L'indirizzo iniziale del pool è maggiore di quello finale".into());
                }
                d.nat.pools.retain(|p| p.name != name);
                d.nat.pools.push(NatPool { name, start, end, prefix });
                Ok(String::new())
            }
            "outside" => Ok("% NAT 'outside source' non è ancora disponibile: usa 'ip nat inside source'".into()),
            _ => {
                pick(arg(t, 1)?, &["source"])?;
                match pick(arg(t, 2)?, &["static", "list"])? {
                    "static" => {
                        let local = parse_ip(arg(t, 3)?)?;
                        let global = parse_ip(arg(t, 4)?)?;
                        d.nat.statics.retain(|s| s.local != local && s.global != global);
                        if !neg {
                            d.nat.statics.push(NatStatic { local, global });
                        }
                        Ok(String::new())
                    }
                    _ => {
                        let acl = arg(t, 3)?.to_string();
                        if neg {
                            d.nat.rules.retain(|r| r.acl != acl);
                            d.state.nat_table.clear();
                            return Ok(String::new());
                        }
                        let overload = t.len() > 6 && t.last().is_some_and(|x| x.len() >= 2 && pick(x, &["overload"]).is_ok());
                        let end = if overload { t.len() - 1 } else { t.len() };
                        if end <= 5 {
                            return Err(INCOMPLETE.into());
                        }
                        let target = match pick(arg(t, 4)?, &["pool", "interface"])? {
                            "pool" => NatTarget::Pool(arg(t, 5)?.to_string()),
                            _ => {
                                let i = d.iface_by_name(&t[5..end].join("")).ok_or("% Invalid interface")?;
                                NatTarget::Interface(d.interfaces[i].name.clone())
                            }
                        };
                        d.nat.rules.retain(|r| r.acl != acl);
                        d.nat.rules.push(NatRule { acl, target, overload });
                        Ok(String::new())
                    }
                }
            }
        }
    }

    fn vlan_cmd(&mut self, net: &mut Network, dev: DeviceId, vlans: Vec<u16>, t: &[&str]) -> Res {
        let (neg, t) = if t[0].eq_ignore_ascii_case("no") && t.len() > 1 { (true, &t[1..]) } else { (false, t) };
        if pick(t[0], &["name", "state", "shutdown", "mtu"])? != "name" {
            return Ok(String::new());
        }
        let d = net.devices.get_mut(&dev).unwrap();
        for v in vlans {
            let name = if neg { format!("VLAN{v:04}") } else { t[1..].join("_") };
            if name.is_empty() {
                return Err(INCOMPLETE.into());
            }
            d.vlans.insert(v, name);
        }
        Ok(String::new())
    }

    fn dhcp_cmd(&mut self, net: &mut Network, dev: DeviceId, pool: String, t: &[&str]) -> Res {
        let (neg, t) = if t[0].eq_ignore_ascii_case("no") && t.len() > 1 { (true, &t[1..]) } else { (false, t) };
        let cmd = pick(t[0], &["network", "default-router", "dns-server", "domain-name", "lease", "option", "netbios-name-server"])?;
        let d = net.devices.get_mut(&dev).unwrap();
        let p = d.dhcp_pools.iter_mut().find(|p| p.name == pool).ok_or("% pool inesistente")?;
        match cmd {
            "network" if neg => p.network = None,
            "default-router" if neg => p.default_router = None,
            "dns-server" if neg => p.dns = None,
            "network" => {
                let ip = parse_ip(arg(t, 1)?)?;
                let prefix = parse_mask(arg(t, 2)?)?;
                p.network = Some(Ipv4Cidr::new(ip, prefix).as_network());
            }
            "default-router" => p.default_router = Some(parse_ip(arg(t, 1)?)?),
            "dns-server" => p.dns = Some(parse_ip(arg(t, 1)?)?),
            _ => {}
        }
        Ok(String::new())
    }

    fn line_cmd(&mut self, t: &[&str]) -> Res {
        let t = if is_kw(t[0], "no", 2) && t.len() > 1 { &t[1..] } else { t };
        pick(
            t[0],
            &[
                "password", "login", "transport", "exec-timeout", "logging", "access-class", "databits", "flowcontrol", "history", "ipv6",
                "motd-banner", "parity", "privilege", "session-limit", "speed", "stopbits", "exec", "autocommand", "escape-character",
                "absolute-timeout", "length", "width",
            ],
        )?;
        Ok(String::new())
    }

}

// ----------------------------------------------------------------------
// Output dei comandi show
// ----------------------------------------------------------------------

fn parse_range(net: &Network, dev: DeviceId, spec: &str) -> Result<Vec<usize>, String> {
    let d = &net.devices[&dev];
    let mut out = Vec::new();
    for part in spec.split(',') {
        let p: String = part.chars().filter(|c| !c.is_whitespace()).collect();
        if p.is_empty() {
            continue;
        }
        let (first, last) = p.split_once('-').unwrap_or((&p, ""));
        let full = expand_iface_name(first).ok_or("% Invalid interface")?;
        let (base, start) = full.rsplit_once('/').ok_or("% Invalid interface range")?;
        let start: u32 = start.parse().map_err(|_| "% Invalid interface range")?;
        let end: u32 = if last.is_empty() { start } else { last.parse().map_err(|_| "% Invalid interface range")? };
        for n in start..=end {
            let i = d.iface_by_name(&format!("{base}/{n}")).ok_or("% Invalid interface range")?;
            out.push(i);
        }
    }
    if out.is_empty() {
        return Err(INCOMPLETE.into());
    }
    Ok(out)
}

fn show_ip_int_brief(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<23}{:<16}{:<4}{:<7}{:<22}{}\n", "Interface", "IP-Address", "OK?", "Method", "Status", "Protocol");
    for (i, ifc) in d.interfaces.iter().enumerate() {
        let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
        let ip = ifc.ip.map(|c| c.addr.to_string()).unwrap_or_else(|| "unassigned".into());
        let method = if ifc.dhcp_client { "DHCP" } else if ifc.ip.is_some() { "manual" } else { "unset" };
        let _ = writeln!(s, "{:<23}{:<16}{:<4}{:<7}{:<22}{}", ifc.name, ip, "YES", method, st, proto);
    }
    s
}

fn show_ip_route(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let table = d.routing_table();
    let mut s = String::from("Codes: C - connected, L - local, S - static, R - RIP, * - candidate default\n\n");
    match table.iter().find(|r| r.network.prefix == 0) {
        Some(r) => {
            let _ = writeln!(s, "Gateway of last resort is {} to network 0.0.0.0\n", r.next_hop.unwrap());
        }
        None => s.push_str("Gateway of last resort is not set\n\n"),
    }
    let mut rows: Vec<(u32, u8, String)> = Vec::new();
    for r in &table {
        let ifn = &d.interfaces[r.iface].name;
        match r.kind {
            RouteKind::Connected => {
                rows.push((u32::from(r.network.addr), r.network.prefix, format!("C    {} is directly connected, {ifn}", r.network)));
                if let Some(ip) = d.interfaces[r.iface].ip {
                    rows.push((u32::from(ip.addr), 32, format!("L    {}/32 is directly connected, {ifn}", ip.addr)));
                }
            }
            RouteKind::Rip => {
                let code = if r.network.prefix == 0 { "R*" } else { "R " };
                rows.push((
                    u32::from(r.network.addr),
                    r.network.prefix,
                    format!("{code}   {} [120/{}] via {}, 00:00:05, {ifn}", r.network, r.metric, r.next_hop.unwrap()),
                ));
            }
            RouteKind::Static | RouteKind::Default => {
                let code = if r.network.prefix == 0 { "S*" } else { "S " };
                rows.push((
                    u32::from(r.network.addr),
                    r.network.prefix,
                    format!("{code}   {} [1/0] via {}", r.network, r.next_hop.unwrap()),
                ));
            }
            RouteKind::Local => {}
        }
    }
    rows.sort();
    for (_, _, r) in rows {
        s.push_str(&r);
        s.push('\n');
    }
    s
}

fn show_arp(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<10}{:<17}{:<11}{:<16}{:<7}{}\n", "Protocol", "Address", "Age (min)", "Hardware Addr", "Type", "Interface");
    let iface_for = |ip: Ipv4Addr| {
        d.interfaces.iter().find(|i| i.ip.is_some_and(|c| c.contains(ip))).map(|i| i.name.clone()).unwrap_or_default()
    };
    let mut rows: Vec<(Ipv4Addr, String)> = Vec::new();
    for ifc in &d.interfaces {
        if let (Some(ip), true) = (ifc.ip, ifc.enabled) {
            rows.push((ip.addr, format!("{:<10}{:<17}{:<11}{:<16}{:<7}{}", "Internet", ip.addr, "-", ifc.mac, "ARPA", ifc.name)));
        }
    }
    for (ip, mac) in &d.state.arp_table {
        rows.push((*ip, format!("{:<10}{:<17}{:<11}{:<16}{:<7}{}", "Internet", ip, "0", mac, "ARPA", iface_for(*ip))));
    }
    rows.sort_by_key(|r| u32::from(r.0));
    for (_, r) in rows {
        s.push_str(&r);
        s.push('\n');
    }
    s
}

fn show_mac(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::from("          Mac Address Table\n-------------------------------------------\n\n");
    s.push_str("Vlan    Mac Address       Type        Ports\n----    -----------       --------    -----\n");
    for ((vlan, mac), port) in &d.state.mac_table {
        let _ = writeln!(s, "{:<8}{:<18}{:<12}{}", vlan, mac.to_string(), "DYNAMIC", short_iface_name(&d.interfaces[*port].name));
    }
    s
}

fn show_vlan(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<5}{:<33}{:<10}{}\n", "VLAN", "Name", "Status", "Ports");
    s.push_str("---- -------------------------------- --------- -------------------------------\n");
    for (id, name) in &d.vlans {
        let ports: Vec<String> = d
            .interfaces
            .iter()
            .filter(|i| i.is_physical() && i.switchport.mode == PortMode::Access && i.switchport.access_vlan == *id)
            .map(|i| short_iface_name(&i.name))
            .collect();
        let chunks: Vec<String> = ports.chunks(4).map(|c| c.join(", ")).collect();
        let first = chunks.first().cloned().unwrap_or_default();
        let _ = writeln!(s, "{:<5}{:<33}{:<10}{}", id, name, "active", first);
        for c in chunks.iter().skip(1) {
            let _ = writeln!(s, "{:<48}{}", "", c);
        }
    }
    s
}

fn show_trunk(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let trunks: Vec<(usize, &crate::device::Interface)> = d
        .interfaces
        .iter()
        .enumerate()
        .filter(|(_, i)| i.is_physical() && i.switchport.mode == PortMode::Trunk)
        .collect();
    let mut s = format!("{:<12}{:<13}{:<15}{:<14}{}\n", "Port", "Mode", "Encapsulation", "Status", "Native vlan");
    for (i, ifc) in &trunks {
        let up = net.port_status(Endpoint { device: dev, iface: *i }).1 == "up";
        let _ = writeln!(
            s,
            "{:<12}{:<13}{:<15}{:<14}{}",
            short_iface_name(&ifc.name),
            "on",
            "802.1q",
            if up { "trunking" } else { "not-trunking" },
            ifc.switchport.native_vlan
        );
    }
    let _ = writeln!(s, "\n{:<12}{}", "Port", "Vlans allowed on trunk");
    for (_, ifc) in &trunks {
        let allowed = ifc.switchport.allowed.as_ref().map(|a| format_vlan_list(a)).unwrap_or_else(|| "1-4094".into());
        let _ = writeln!(s, "{:<12}{}", short_iface_name(&ifc.name), allowed);
    }
    s
}

fn show_interface(net: &Network, dev: DeviceId, i: usize) -> String {
    let d = &net.devices[&dev];
    let ifc = &d.interfaces[i];
    let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
    let mut s = format!("{} is {st}, line protocol is {proto}\n", ifc.name);
    let _ = writeln!(s, "  Hardware is NPT virtual, address is {} (bia {})", ifc.mac, ifc.mac);
    if !ifc.description.is_empty() {
        let _ = writeln!(s, "  Description: {}", ifc.description);
    }
    if let Some(ip) = ifc.ip {
        let _ = writeln!(s, "  Internet address is {ip}");
    }
    if let IfaceKind::Sub { vlan, .. } = ifc.kind {
        let _ = writeln!(s, "  Encapsulation 802.1Q Virtual LAN, Vlan ID {vlan}");
    }
    s
}

fn show_dhcp_binding(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<17}{:<29}{:<19}{}\n", "IP address", "Client-ID/Hardware address", "Lease expiration", "Type");
    for l in &d.dhcp_leases {
        let _ = writeln!(s, "{:<17}{:<29}{:<19}{}", l.ip, l.mac.to_string(), "--", "Automatic");
    }
    s
}

fn show_dhcp_pool(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::new();
    for p in &d.dhcp_pools {
        let used = d.dhcp_leases.iter().filter(|l| p.network.is_some_and(|n| n.contains(l.ip))).count();
        let _ = writeln!(
            s,
            "Pool {} :\n Network: {}\n Default router: {}\n DNS server: {}\n Leased addresses: {used}\n",
            p.name,
            p.network.map(|n| n.to_string()).unwrap_or("-".into()),
            p.default_router.map(|n| n.to_string()).unwrap_or("-".into()),
            p.dns.map(|n| n.to_string()).unwrap_or("-".into()),
        );
    }
    s
}

fn show_neighbors(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<17}{:<17}{:<12}{}\n", "Device ID", "Local Intrfce", "Platform", "Port ID");
    for (i, ifc) in d.interfaces.iter().enumerate() {
        if let Some((pd, pi)) = net.peer_of(Endpoint { device: dev, iface: i }) {
            let p = &net.devices[&pd];
            if p.kind.has_cli() {
                let _ = writeln!(s, "{:<17}{:<17}{:<12}{}", p.name, short_iface_name(&ifc.name), p.kind.model(), short_iface_name(&p.interfaces[pi].name));
            }
        }
    }
    s
}

/// IPv6 in maiuscolo, come lo mostra IOS.
fn up6(ip: Ipv6Addr) -> String {
    ip.to_string().to_uppercase()
}

fn route6_text(r: &StaticRoute6) -> String {
    let mut s = format!("{}/{}", up6(r.network.addr), r.network.prefix);
    if let Some(i) = &r.iface {
        s += &format!(" {i}");
    }
    if let Some(n) = r.next_hop {
        s += &format!(" {}", up6(n));
    }
    s
}

fn show_ip_protocols(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let Some(rip) = &d.rip else { return String::new() };
    let mut s = String::from("Routing Protocol is \"rip\"\n");
    s.push_str("  Sending updates every 30 seconds (in NPT easy: a ogni cambiamento della rete)\n");
    s.push_str("  Outgoing update filter list for all interfaces is not set\n  Incoming update filter list for all interfaces is not set\n");
    let _ = writeln!(s, "  Redistributing: rip{}", if rip.redistribute_static { ", static" } else { "" });
    let (send, recv) = match rip.version {
        None => ("1".to_string(), "1 2".to_string()),
        Some(v) => (v.to_string(), v.to_string()),
    };
    let _ = writeln!(s, "  Default version control: send version {send}, receive version {recv}");
    let _ = writeln!(s, "    {:<22}{:<6}{}", "Interface", "Send", "Recv");
    for i in net.rip_interfaces(dev) {
        let name = &d.interfaces[i].name;
        if !rip.passive.contains(name) {
            let _ = writeln!(s, "    {:<22}{:<6}{}", name, send, recv);
        }
    }
    let _ = writeln!(s, "  Automatic network summarization is {}in effect", if rip.auto_summary { "" } else { "not " });
    s.push_str("  Maximum path: 4\n  Routing for Networks:\n");
    for n in &rip.networks {
        let _ = writeln!(s, "\t{n}");
    }
    if !rip.passive.is_empty() {
        s.push_str("  Passive Interface(s):\n");
        for p in &rip.passive {
            let _ = writeln!(s, "\t{p}");
        }
    }
    s.push_str("  Routing Information Sources:\n\tGateway         Distance      Last Update\n");
    let mut gws: Vec<Ipv4Addr> = d.state.rip_routes.iter().map(|r| r.next_hop).collect();
    gws.sort();
    gws.dedup();
    for g in gws {
        let _ = writeln!(s, "\t{:<16}{:<14}00:00:05", g.to_string(), 120);
    }
    s.push_str("  Distance: (default is 120)");
    s
}

fn show_rip_database(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::new();
    for i in net.rip_interfaces(dev) {
        let c = d.interfaces[i].ip.unwrap().as_network();
        let _ = writeln!(s, "{c}    directly connected, {}", d.interfaces[i].name);
    }
    for r in &d.state.rip_routes {
        let _ = writeln!(s, "{}\n    [{}] via {}, 00:00:05, {}", r.network, r.metric, r.next_hop, d.interfaces[r.iface].name);
    }
    s
}

fn show_acls(net: &Network, dev: DeviceId, only: Option<&str>) -> Res {
    let d = &net.devices[&dev];
    if let Some(n) = only {
        if !d.acls.contains_key(n) {
            return Ok(String::new());
        }
    }
    let mut s = String::new();
    for (name, acl) in d.acls.iter().filter(|(n, _)| only.is_none_or(|o| o == n.as_str())) {
        let kind = if acl.extended { "Extended" } else { "Standard" };
        let _ = writeln!(s, "{kind} IP access list {name}");
        for (i, r) in acl.rules.iter().enumerate() {
            let seq = acl.seq(i);
            let hits = d.state.acl_hits.get(&(name.clone(), seq as usize)).copied().unwrap_or(0);
            let m = if hits > 0 { format!(" ({hits} match(es))") } else { String::new() };
            let _ = writeln!(s, "    {seq} {}{m}", r.text(acl.extended));
        }
    }
    Ok(s)
}

fn show_nat_translations(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<5}{:<22}{:<22}{:<22}{}\n", "Pro", "Inside global", "Inside local", "Outside local", "Outside global");
    for e in &d.state.nat_table {
        let pro = if e.proto == 1 { "icmp" } else { "udp" };
        let g = format!("{}:{}", e.global, e.global_port);
        let l = format!("{}:{}", e.local, e.local_port);
        let o = format!("{}:{}", e.outside, e.global_port);
        let _ = writeln!(s, "{:<5}{:<22}{:<22}{:<22}{}", pro, g, l, o, o);
    }
    for st in &d.nat.statics {
        let _ = writeln!(s, "{:<5}{:<22}{:<22}{:<22}{}", "---", st.global.to_string(), st.local.to_string(), "---", "---");
    }
    s
}

fn show_nat_statistics(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let side = |want: NatSide| -> String {
        d.interfaces.iter().filter(|i| i.nat == want).map(|i| i.name.clone()).collect::<Vec<_>>().join(", ")
    };
    format!(
        "Total translations: {} ({} static, {} dynamic)\nOutside interfaces: {}\nInside interfaces: {}\nDynamic mappings: {}",
        d.state.nat_table.len() + d.nat.statics.len(),
        d.nat.statics.len(),
        d.state.nat_table.len(),
        side(NatSide::Outside),
        side(NatSide::Inside),
        d.nat.rules.len()
    )
}

fn show_ipv6_int_brief(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::new();
    for (i, ifc) in d.interfaces.iter().enumerate() {
        let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
        let _ = writeln!(s, "{:<27}[{st}/{proto}]", ifc.name);
        if d.ipv6_active(i) {
            let _ = writeln!(s, "    {}", up6(ifc.link_local6()));
            for c in &ifc.ipv6 {
                let _ = writeln!(s, "    {}", up6(c.addr));
            }
        } else {
            s.push_str("    unassigned\n");
        }
    }
    s
}

fn show_ipv6_route(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let table = d.routing_table6();
    let mut rows = Vec::new();
    for r in &table {
        let ifn = &d.interfaces[r.iface].name;
        let net6 = format!("{}/{}", up6(r.network.addr), r.network.prefix);
        match r.kind {
            RouteKind::Connected => {
                rows.push(format!("C   {net6} [0/0]\n     via {ifn}, directly connected"));
                for c in d.interfaces[r.iface].ipv6.iter().filter(|c| c.as_network() == r.network) {
                    rows.push(format!("L   {}/128 [0/0]\n     via {ifn}, receive", up6(c.addr)));
                }
            }
            _ => {
                let via = r.next_hop.map(up6).unwrap_or_else(|| ifn.clone());
                rows.push(format!("S   {net6} [1/0]\n     via {via}, {ifn}"));
            }
        }
    }
    format!(
        "IPv6 Routing Table - default - {} entries\nCodes: C - Connected, L - Local, S - Static\n\n{}",
        rows.len(),
        rows.join("\n")
    )
}

fn show_ipv6_neighbors(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<42}{:<4}{:<16}{:<6}{}\n", "IPv6 Address", "Age", "Link-layer Addr", "State", "Interface");
    for (ip, mac) in &d.state.nd_table {
        let ifn = d
            .interfaces
            .iter()
            .find(|i| i.ipv6.iter().any(|c| c.contains(*ip)))
            .or_else(|| d.interfaces.iter().enumerate().find(|(n, _)| d.iface_up(*n) && d.ipv6_active(*n)).map(|(_, i)| i))
            .map(|i| i.name.clone())
            .unwrap_or_default();
        let _ = writeln!(s, "{:<42}{:<4}{:<16}{:<6}{}", up6(*ip), "0", mac.to_string(), "REACH", ifn);
    }
    s
}

/// `show ip interface [NOME]`: dettagli IP, comprese le ACL applicate.
fn show_ip_interface(net: &Network, dev: DeviceId, i: usize) -> String {
    let d = &net.devices[&dev];
    let ifc = &d.interfaces[i];
    let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
    let mut s = format!("{} is {st}, line protocol is {proto}\n", ifc.name);
    let Some(ip) = ifc.ip else {
        s.push_str("  Internet protocol processing disabled\n");
        return s;
    };
    let not_set = |x: &Option<String>| x.clone().unwrap_or_else(|| "not set".into());
    let _ = writeln!(s, "  Internet address is {ip}");
    s.push_str("  Broadcast address is 255.255.255.255\n");
    let _ = writeln!(s, "  Address determined by {}", if ifc.dhcp_client { "DHCP" } else { "setup command" });
    s.push_str("  MTU is 1500 bytes\n");
    let _ = writeln!(s, "  Helper address is {}", ifc.helper.map(|h| h.to_string()).unwrap_or("not set".into()));
    s.push_str("  Directed broadcast forwarding is disabled\n");
    let _ = writeln!(s, "  Outgoing access list is {}", not_set(&ifc.acl_out));
    let _ = writeln!(s, "  Inbound  access list is {}", not_set(&ifc.acl_in));
    s.push_str("  Proxy ARP is enabled\n  Security level is default\n  Split horizon is enabled\n");
    s.push_str("  ICMP redirects are always sent\n  ICMP unreachables are always sent\n  ICMP mask replies are never sent\n");
    match ifc.nat {
        NatSide::Inside => s.push_str("  IP NAT inside\n"),
        NatSide::Outside => s.push_str("  IP NAT outside\n"),
        NatSide::None => {}
    }
    s
}

/// `show interfaces status` (switch)
fn show_interfaces_status(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = format!("{:<10}{:<19}{:<13}{:<11}{:<8}{:<6}{}\n", "Port", "Name", "Status", "Vlan", "Duplex", "Speed", "Type");
    for (i, ifc) in d.interfaces.iter().enumerate().filter(|(_, i)| i.is_physical()) {
        let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
        let status = if st == "administratively down" { "disabled" } else if proto == "up" { "connected" } else { "notconnect" };
        let vlan = if ifc.switchport.mode == PortMode::Trunk { "trunk".to_string() } else { ifc.switchport.access_vlan.to_string() };
        let ty = if ifc.is_gigabit() { "10/100/1000BaseTX" } else { "10/100BaseTX" };
        let desc: String = ifc.description.chars().take(18).collect();
        let _ = writeln!(s, "{:<10}{:<19}{:<13}{:<11}{:<8}{:<6}{}", short_iface_name(&ifc.name), desc, status, vlan, "auto", "auto", ty);
    }
    s
}

/// `show interfaces switchport` (switch)
fn show_interfaces_switchport(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let vname = |v: u16| d.vlans.get(&v).map(|n| format!("{v} ({n})")).unwrap_or_else(|| format!("{v} (Inactive)"));
    let mut out = Vec::new();
    for (i, ifc) in d.interfaces.iter().enumerate().filter(|(_, i)| i.is_physical()) {
        let sp = &ifc.switchport;
        let up = net.port_status(Endpoint { device: dev, iface: i }).1 == "up";
        let (admin, oper) = match sp.mode {
            PortMode::Access => ("static access", if up { "static access" } else { "down" }),
            PortMode::Trunk => ("trunk", if up { "trunk" } else { "down" }),
        };
        let allowed = sp.allowed.as_ref().map(|a| format_vlan_list(a)).unwrap_or_else(|| "ALL".into());
        out.push(format!(
            "Name: {}\nSwitchport: Enabled\nAdministrative Mode: {admin}\nOperational Mode: {oper}\nAdministrative Trunking Encapsulation: dot1q\n\
             Negotiation of Trunking: Off\nAccess Mode VLAN: {}\nTrunking Native Mode VLAN: {}\nTrunking VLANs Enabled: {allowed}\nVoice VLAN: none\n",
            short_iface_name(&ifc.name),
            vname(sp.access_vlan),
            vname(sp.native_vlan),
        ));
    }
    out.join("\n")
}

/// `show spanning-tree` (switch): ruolo e stato delle porte attive.
fn show_spanning_tree(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::from("VLAN0001\n  Spanning tree enabled protocol ieee\n");
    let _ = writeln!(s, "  Bridge ID  Priority    32769  (priority 32768 sys-id-ext 1)\n             Address     {}", net.bridge_id(dev));
    s.push_str("  (NPT easy: un solo albero per tutte le VLAN, ricalcolato a ogni cambiamento)\n\n");
    let _ = writeln!(s, "{:<17}{:<5}{:<4}{:<10}{:<9}{}", "Interface", "Role", "Sts", "Cost", "Prio.Nbr", "Type");
    s.push_str("---------------- ---- --- --------- -------- --------------------------------\n");
    for (i, ifc) in d.interfaces.iter().enumerate().filter(|(_, i)| i.is_physical()) {
        let ep = Endpoint { device: dev, iface: i };
        if net.port_status(ep).1 != "up" {
            continue;
        }
        let (role, sts) = if net.port_blocked(ep) { ("Altn", "BLK") } else { ("Desg", "FWD") };
        let cost = if ifc.is_gigabit() { 4 } else { 19 };
        let _ = writeln!(s, "{:<17}{:<5}{:<4}{:<10}{:<9}{}", short_iface_name(&ifc.name), role, sts, cost, format!("128.{}", i + 1), "P2p");
    }
    s
}

/// `show protocols`
fn show_protocols(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::from("Global values:\n  Internet Protocol routing is enabled\n");
    if d.rip.is_some() {
        s.push_str("  Routing Protocol is \"rip\"\n");
    }
    for (i, ifc) in d.interfaces.iter().enumerate() {
        let (st, proto) = net.port_status(Endpoint { device: dev, iface: i });
        let _ = writeln!(s, "{} is {st}, line protocol is {proto}", ifc.name);
        if let Some(ip) = ifc.ip {
            let _ = writeln!(s, "  Internet address is {ip}");
        }
    }
    s
}

/// `show controllers`: tipo di cavo e clock sulle porte seriali.
fn show_controllers(net: &Network, dev: DeviceId) -> String {
    let d = &net.devices[&dev];
    let mut s = String::new();
    for (i, ifc) in d.interfaces.iter().enumerate() {
        if ifc.is_serial() {
            let cable = if net.peer_of(Endpoint { device: dev, iface: i }).is_some() { "DCE V.35, clock rate 2000000" } else { "No cable attached" };
            let _ = writeln!(s, "Interface {}\nHardware is PowerQUICC MPC860\n{cable}\n", ifc.name);
        } else if ifc.is_physical() {
            let _ = writeln!(s, "Interface {}\nHardware is NPT virtual Ethernet, address is {}\n", ifc.name, ifc.mac);
        }
    }
    s
}

fn show_clock(net: &Network) -> String {
    let secs = net.tick / 10;
    format!("*{:02}:{:02}:{:02}.000 UTC Mon Mar 1 1993", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

fn show_flash() -> String {
    format!(
        "Directory of flash:/\n\n    1  -rw-    33591768          <no date>  npt-easy-universalk9-mz.SPA.{}.bin\n\n\
         255744000 bytes total (222152232 bytes free)",
        env!("CARGO_PKG_VERSION")
    )
}
