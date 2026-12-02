//! Stato dell'applicazione, barra superiore e disposizione dei pannelli.

use crate::devwin::DevWin;
use crate::platform::{self, Loaded};
use eframe::egui::{self, Color32, RichText, Vec2};
use npt_core::sim::CableKind;
use npt_core::{DeviceId, DeviceKind, LinkId, Network};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

pub const LINK_UP: Color32 = Color32::from_rgb(40, 170, 80);
pub const LINK_DOWN: Color32 = Color32::from_rgb(210, 60, 50);
pub const SELECT: Color32 = Color32::from_rgb(255, 160, 0);
pub const ACCENT: Color32 = Color32::from_rgb(55, 110, 190);

/// Colore delle buste in simulazione e della legenda, per protocollo.
pub fn proto_color(proto: &str) -> Color32 {
    match proto {
        "ARP" => Color32::from_rgb(240, 190, 30),
        "DHCP" => Color32::from_rgb(60, 170, 220),
        "DNS" => Color32::from_rgb(90, 190, 120),
        "RIP" => Color32::from_rgb(230, 90, 60),
        "NDP" => Color32::from_rgb(200, 160, 90),
        "ICMPv6" => Color32::from_rgb(220, 80, 170),
        _ => Color32::from_rgb(150, 80, 200),
    }
}

pub const LEGEND: [&str; 7] = ["ICMP", "ARP", "DHCP", "DNS", "RIP", "ICMPv6", "NDP"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Place(DeviceKind),
    Cable,
    Delete,
    /// "Simple PDU": clic sulla sorgente, poi sulla destinazione.
    Pdu,
    Note,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Realtime,
    Simulation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Device(DeviceId),
    Link(LinkId),
    Note(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SideTab {
    Info,
    Simulation,
    Pdus,
}

pub struct PortDialog {
    pub a: DeviceId,
    pub b: DeviceId,
    pub ia: usize,
    pub ib: usize,
    /// `None` = scelta automatica.
    pub cable: Option<CableKind>,
}

/// Azione che farebbe perdere le modifiche non salvate: chiede conferma prima.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    New,
    Open,
    Example(usize),
    Quit,
    #[allow(dead_code)]
    OpenPath,
}

/// PDU creata con lo strumento "Simple PDU".
pub struct UserPdu {
    pub src: DeviceId,
    pub dst: DeviceId,
    pub dst_ip: IpAddr,
    pub ping_index: usize,
}

pub struct NptApp {
    pub net: Network,
    pub tool: Tool,
    pub mode: Mode,
    pub selection: Option<Selection>,
    pub cable_from: Option<DeviceId>,
    pub pdu_from: Option<DeviceId>,
    pub port_dialog: Option<PortDialog>,
    pub pan: Vec2,
    pub zoom: f32,
    pub side_tab: SideTab,
    pub windows: BTreeMap<DeviceId, DevWin>,
    pub pdus: Vec<UserPdu>,
    pub sim_playing: bool,
    pub sim_progress: f32,
    pub sim_speed: f32,
    pub selected_event: Option<usize>,
    pub file: Option<PathBuf>,
    /// Nome del file (anche dove non c'è un percorso, es. sul web).
    pub file_name: Option<String>,
    open_tx: Sender<Result<Loaded, String>>,
    open_rx: Receiver<Result<Loaded, String>>,
    /// Android: finestra "Apri/Salva" sui progetti nella memoria dell'app.
    #[allow(dead_code)]
    files_win: Option<String>,
    pub dirty: bool,
    pub status: String,
    last_title: String,
    show_about: bool,
    show_help: bool,
    /// Pannello laterale destro visibile (sugli schermi stretti parte chiuso).
    pub show_side: Option<bool>,
    /// Azione in attesa della conferma "scartare le modifiche?".
    pending: Option<Pending>,
    /// Android: progetto da aprire dopo la conferma.
    #[allow(dead_code)]
    pending_path: Option<PathBuf>,
    /// La chiusura della finestra è stata confermata.
    allow_close: bool,
    quit_now: bool,
}

impl Default for NptApp {
    fn default() -> Self {
        Self::new()
    }
}

impl NptApp {
    pub fn new() -> Self {
        let (open_tx, open_rx) = channel();
        Self {
            net: Network::new(),
            tool: Tool::Select,
            mode: Mode::Realtime,
            selection: None,
            cable_from: None,
            pdu_from: None,
            port_dialog: None,
            pan: Vec2::ZERO,
            zoom: 1.0,
            side_tab: SideTab::Info,
            windows: BTreeMap::new(),
            pdus: Vec::new(),
            sim_playing: false,
            sim_progress: 0.0,
            sim_speed: 1.5,
            selected_event: None,
            file: None,
            file_name: None,
            open_tx,
            open_rx,
            files_win: None,
            dirty: false,
            status: "Pronto. Scegli un dispositivo e clicca sull'area di lavoro.".into(),
            last_title: String::new(),
            show_about: false,
            show_help: false,
            show_side: None,
            pending: None,
            pending_path: None,
            allow_close: false,
            quit_now: false,
        }
    }

    /// Esegue un'azione che sostituisce il progetto, chiedendo conferma se ci sono modifiche non salvate.
    pub fn request(&mut self, action: Pending) {
        if self.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: Pending) {
        match action {
            Pending::New => self.new_file(),
            Pending::Open => self.open_dialog(),
            Pending::Example(i) => {
                if let Some((name, json)) = crate::EXAMPLES.get(i) {
                    self.load_example(name, json);
                }
            }
            Pending::Quit => {
                self.allow_close = true;
                self.quit_now = true;
            }
            Pending::OpenPath => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(p) = self.pending_path.take() {
                    self.open_path(p);
                }
            }
        }
    }

    /// Finestra "Modifiche non salvate".
    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else { return };
        let mut choice = None;
        egui::Window::new("Modifiche non salvate")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Il progetto ha modifiche non salvate: andranno perse.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("💾 Salva prima").clicked() {
                        choice = Some(0);
                    }
                    if ui.button("Scarta le modifiche").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Annulla").clicked() {
                        choice = Some(2);
                    }
                });
            });
        match choice {
            Some(0) => {
                self.pending = None;
                self.save(false);
                if !self.dirty {
                    self.perform(action);
                }
            }
            Some(1) => {
                self.pending = None;
                self.dirty = false;
                self.perform(action);
            }
            Some(_) => {
                self.pending = None;
                self.pending_path = None;
            }
            None => {}
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_path(&mut self, path: PathBuf) {
        let r = platform::read_path(path);
        self.load(r);
    }

    /// Carica un progetto letto da file (o mostra l'errore).
    fn load(&mut self, r: Result<Loaded, String>) {
        match r.and_then(|l| Network::from_json(&l.text).map(|n| (n, l))) {
            Ok((net, l)) => {
                let (tx, rx) = (std::mem::replace(&mut self.open_tx, channel().0), std::mem::replace(&mut self.open_rx, channel().1));
                *self = Self::new();
                self.open_tx = tx;
                self.open_rx = rx;
                self.net = net;
                self.status = format!("Aperto {}", l.name);
                self.file_name = Some(l.name);
                self.file = l.path;
            }
            Err(e) => self.status = format!("Errore apertura: {e}"),
        }
    }

    /// Carica un esempio incorporato nel programma.
    pub fn load_example(&mut self, name: &str, json: &str) {
        self.load(Ok(Loaded { name: name.into(), text: json.into(), path: None }));
        self.file_name = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        while let Ok(r) = self.open_rx.try_recv() {
            self.load(r);
        }
        // Associazioni Wi-Fi e protocolli di routing seguono i cambiamenti della rete:
        // in tempo reale convergono subito, in simulazione i pacchetti si vedono viaggiare.
        if self.net.refresh() && self.mode == Mode::Realtime {
            self.net.run_until_idle(npt_core::sim::REALTIME_MAX_TICKS);
        }
        // Chiusura della finestra (desktop): conferma se ci sono modifiche non salvate.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        if self.quit_now {
            self.quit_now = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        #[cfg(target_arch = "wasm32")]
        platform::set_dirty_flag(self.dirty);
        self.handle_keys(&ctx);
        self.top_bar(ui);
        self.status_bar(ui);
        let show_side = *self.show_side.get_or_insert(ui.max_rect().width() >= 900.0);
        self.tools_panel(ui);
        if show_side {
            self.side_panel(ui);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(244, 246, 249)))
            .show(ui, |ui| self.canvas(ui));
        self.device_windows(&ctx);
        self.port_dialog_window(&ctx);
        self.about_window(&ctx);
        self.help_window(&ctx);
        self.confirm_window(&ctx);
        #[cfg(target_os = "android")]
        self.files_window(&ctx);
        self.sim_animate(&ctx);
        self.update_title(&ctx);
    }

    // ------------------------------------------------------------------
    // File
    // ------------------------------------------------------------------

    fn new_file(&mut self) {
        let (tx, rx) = (std::mem::replace(&mut self.open_tx, channel().0), std::mem::replace(&mut self.open_rx, channel().1));
        *self = Self { status: "Nuovo progetto".into(), open_tx: tx, open_rx: rx, ..Self::new() };
    }

    fn open_dialog(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.files_win = Some(String::new());
        }
        #[cfg(not(target_os = "android"))]
        platform::pick_open(self.open_tx.clone());
    }

    fn save(&mut self, save_as: bool) {
        let json = match self.net.to_json() {
            Ok(j) => j,
            Err(e) => {
                self.status = format!("Errore salvataggio: {e}");
                return;
            }
        };
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let r = platform::save(&json, self.file.as_deref(), save_as);
        #[cfg(target_arch = "wasm32")]
        let r = {
            let _ = save_as;
            platform::download(&json, self.file_name.as_deref().unwrap_or("rete.npt")).map(Some)
        };
        #[cfg(target_os = "android")]
        let r: Result<Option<platform::Saved>, String> = match (&self.file_name, save_as) {
            (Some(n), false) => platform::save_named(&json, n.trim_end_matches(".npt")).map(Some),
            _ => {
                self.files_win = Some(self.file_name.clone().unwrap_or_else(|| "rete".into()).trim_end_matches(".npt").to_string());
                Ok(None)
            }
        };
        match r {
            Ok(Some(saved)) => {
                self.status = format!("Salvato {}", saved.name);
                self.file_name = saved.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).or(Some(saved.name));
                self.file = saved.path;
                self.dirty = false;
            }
            Ok(None) => {}
            Err(e) => self.status = format!("Errore salvataggio: {e}"),
        }
    }

    /// Android: elenco dei progetti salvati nella memoria dell'app, con apertura e salvataggio.
    #[cfg(target_os = "android")]
    fn files_window(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.files_win.clone() else { return };
        let mut open = true;
        let mut action: Option<Result<(), PathBuf>> = None;
        egui::Window::new("Progetti").open(&mut open).collapsible(false).default_width(360.0).show(ctx, |ui| {
            ui.label(RichText::new("Salva il progetto corrente").strong());
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut name);
                if ui.button("💾 Salva").clicked() {
                    action = Some(Ok(()));
                }
            });
            ui.separator();
            ui.label(RichText::new("Apri un progetto salvato").strong());
            let files = platform::list_saved();
            if files.is_empty() {
                ui.label("Nessun progetto salvato.");
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for f in files {
                    let label = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if ui.button(format!("📂 {label}")).clicked() {
                        action = Some(Err(f));
                    }
                }
            });
        });
        self.files_win = if open { Some(name.clone()) } else { None };
        match action {
            Some(Ok(())) => {
                match self.net.to_json().and_then(|j| platform::save_named(&j, &name)) {
                    Ok(saved) => {
                        self.status = format!("Salvato {}", saved.name);
                        self.file_name = Some(saved.name);
                        self.file = saved.path;
                        self.dirty = false;
                    }
                    Err(e) => self.status = format!("Errore salvataggio: {e}"),
                }
                self.files_win = None;
            }
            Some(Err(path)) => {
                self.files_win = None;
                self.pending_path = Some(path);
                self.request(Pending::OpenPath);
            }
            None => {}
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let name = self.file_name.clone().unwrap_or_else(|| "Senza titolo".into());
        let title = format!("{}{name} — NPT easy", if self.dirty { "• " } else { "" });
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    // ------------------------------------------------------------------
    // Azioni comuni
    // ------------------------------------------------------------------

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            platform::toggle_fullscreen(ctx);
        }
        // Mentre si scrive in un campo (CLI, prompt, moduli) le scorciatoie non valgono:
        // Ctrl+N nella CLI non deve cancellare il progetto.
        if ctx.egui_wants_keyboard_input() || self.pending.is_some() {
            return;
        }
        let (save, open, new) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::S),
                i.modifiers.command && i.key_pressed(egui::Key::O),
                i.modifiers.command && i.key_pressed(egui::Key::N),
            )
        });
        if save {
            self.save(false);
        }
        if open {
            self.request(Pending::Open);
        }
        if new {
            self.request(Pending::New);
        }
        let (del, esc) = ctx.input(|i| {
            (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace), i.key_pressed(egui::Key::Escape))
        });
        if del && self.port_dialog.is_none() {
            self.delete_selection();
        }
        if esc {
            self.set_tool(Tool::Select);
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.cable_from = None;
        self.pdu_from = None;
        self.status = match tool {
            Tool::Select => "Seleziona e trascina i dispositivi. Doppio clic per aprirne la configurazione.".into(),
            Tool::Place(k) => format!("Clicca sull'area di lavoro per aggiungere un {}", k.label()),
            Tool::Cable => "Cavo: clicca il primo dispositivo, poi il secondo.".into(),
            Tool::Delete => "Elimina: clicca un dispositivo, un cavo o una nota.".into(),
            Tool::Pdu => "PDU semplice (ping): clicca la sorgente, poi la destinazione.".into(),
            Tool::Note => "Nota: clicca sull'area di lavoro per aggiungere una nota.".into(),
        };
    }

    /// Elimina l'elemento selezionato (dispositivo, cavo o nota).
    pub fn delete_selection(&mut self) {
        match self.selection.take() {
            Some(Selection::Device(d)) => self.delete_device(d),
            Some(Selection::Link(l)) => self.delete_link(l),
            Some(Selection::Note(n)) => self.delete_note(n),
            None => {}
        }
    }

    /// Elimina una nota mantenendo valida la selezione delle altre.
    pub fn delete_note(&mut self, n: usize) {
        if n >= self.net.notes.len() {
            return;
        }
        self.net.notes.remove(n);
        self.selection = match self.selection {
            Some(Selection::Note(s)) if s == n => None,
            Some(Selection::Note(s)) if s > n => Some(Selection::Note(s - 1)),
            other => other,
        };
        self.dirty = true;
    }

    pub fn delete_device(&mut self, d: DeviceId) {
        // Chiude le operazioni in corso che riguardano il dispositivo.
        if self.port_dialog.as_ref().is_some_and(|p| p.a == d || p.b == d) {
            self.port_dialog = None;
        }
        if self.cable_from == Some(d) {
            self.cable_from = None;
        }
        if self.pdu_from == Some(d) {
            self.pdu_from = None;
        }
        if self.selection == Some(Selection::Device(d)) {
            self.selection = None;
        }
        let name = self.net.device_name(d);
        self.net.remove_device(d);
        self.windows.remove(&d);
        self.pdus.retain(|p| p.src != d && p.dst != d);
        self.dirty = true;
        self.status = format!("Eliminato {name}");
    }

    pub fn delete_link(&mut self, l: LinkId) {
        self.net.disconnect(l);
        self.dirty = true;
        self.status = "Cavo rimosso".into();
    }

    /// Apre (o porta in primo piano) la finestra di un dispositivo.
    pub fn open_window(&mut self, id: DeviceId) {
        if !self.windows.contains_key(&id) {
            let w = DevWin::new(&self.net, id);
            self.windows.insert(id, w);
        }
    }

    /// Apre la finestra di un dispositivo per nome; `Nome@scheda` sceglie la scheda.
    pub fn open_window_by_name(&mut self, spec: &str) {
        let (name, tab) = spec.split_once('@').unwrap_or((spec, ""));
        if let Some(id) = self.net.device_by_name(name) {
            self.selection = Some(Selection::Device(id));
            self.open_window(id);
            if let Some(w) = self.windows.get_mut(&id) {
                w.select_tab(tab);
            }
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        match mode {
            Mode::Simulation => {
                self.net.events.clear();
                self.selected_event = None;
                self.side_tab = SideTab::Simulation;
                self.show_side = Some(true);
                self.status = "Simulazione: crea una PDU (✉) o un ping, poi usa ▶ o ⏭.".into();
            }
            Mode::Realtime => {
                self.sim_playing = false;
                self.net.run_until_idle(npt_core::sim::REALTIME_MAX_TICKS);
                if self.side_tab == SideTab::Simulation {
                    self.side_tab = SideTab::Info;
                }
                self.status = "Tempo reale".into();
            }
        }
    }

    /// Esegue (o accoda, in simulazione) un ping da `src` all'IP di `dst`.
    /// Usa IPv4 se possibile, altrimenti l'indirizzo IPv6 globale.
    pub fn send_pdu(&mut self, src: DeviceId, dst: DeviceId) {
        if self.mode == Mode::Realtime {
            self.net.converge();
        }
        let d = self.net.device(dst);
        let s = self.net.device(src);
        let v4 = d.and_then(|d| d.primary_ip()).map(|c| IpAddr::V4(c.addr)).filter(|_| s.is_some_and(|s| s.primary_ip().is_some()));
        let v6 = d.and_then(|d| d.primary_ip6()).map(|c| IpAddr::V6(c.addr));
        let Some(dst_ip) = v4.or(v6).or(d.and_then(|d| d.primary_ip()).map(|c| IpAddr::V4(c.addr))) else {
            self.status = format!("{} non ha un indirizzo IP", self.net.device_name(dst));
            return;
        };
        match self.net.ping_ttl(src, dst_ip, None) {
            Ok(idx) => {
                self.pdus.push(UserPdu { src, dst, dst_ip, ping_index: idx });
                if self.mode == Mode::Realtime {
                    self.net.run_until_idle(npt_core::sim::REALTIME_MAX_TICKS);
                } else {
                    self.sim_progress = 0.0;
                    self.side_tab = SideTab::Simulation;
                }
                self.status = format!("PDU: {} → {} ({dst_ip})", self.net.device_name(src), self.net.device_name(dst));
            }
            Err(e) => self.status = e,
        }
    }

    // ------------------------------------------------------------------
    // Barra superiore e di stato
    // ------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.label(RichText::new("NPT").strong().size(18.0).color(ACCENT));
                if ui.ctx().content_rect().width() >= 760.0 {
                    ui.label(RichText::new("easy").italics().size(13.0));
                }
                ui.separator();
                ui.menu_button("File", |ui| {
                    if ui.button("Nuovo            Ctrl+N").clicked() {
                        self.request(Pending::New);
                    }
                    if ui.button("Apri…            Ctrl+O").clicked() {
                        self.request(Pending::Open);
                    }
                    if ui.button("Salva            Ctrl+S").clicked() {
                        self.save(false);
                    }
                    if ui.button("Salva con nome…").clicked() {
                        self.save(true);
                    }
                    ui.menu_button("Esempi", |ui| {
                        for (i, (name, _)) in crate::EXAMPLES.iter().enumerate() {
                            if ui.button(*name).clicked() {
                                self.request(Pending::Example(i));
                            }
                        }
                    });
                    if !cfg!(any(target_arch = "wasm32", target_os = "android")) {
                        ui.separator();
                        if ui.button("Esci").clicked() {
                            self.request(Pending::Quit);
                        }
                    }
                });
                ui.menu_button("Modifica", |ui| {
                    if ui.button("Elimina selezione   Canc").clicked() {
                        self.delete_selection();
                    }
                    if ui.button("Azzera tabelle ARP/MAC di tutti").clicked() {
                        self.net.reset_runtime();
                        self.pdus.clear();
                        self.selected_event = None;
                        self.status = "Stato dinamico della rete azzerato".into();
                    }
                });
                ui.menu_button("Visualizza", |ui| {
                    if ui.button("Zoom +").clicked() {
                        self.zoom = (self.zoom * 1.2).min(3.0);
                    }
                    if ui.button("Zoom −").clicked() {
                        self.zoom = (self.zoom / 1.2).max(0.3);
                    }
                    if ui.button("Zoom 100% / centra").clicked() {
                        self.zoom = 1.0;
                        self.pan = Vec2::ZERO;
                    }
                    ui.separator();
                    if ui.button("Schermo intero      F11").clicked() {
                        platform::toggle_fullscreen(ui.ctx());
                    }
                });
                ui.menu_button("Aiuto", |ui| {
                    if ui.button("Guida rapida").clicked() {
                        self.show_help = true;
                    }
                    if ui.button("Informazioni su NPT easy").clicked() {
                        self.show_about = true;
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let narrow = ui.ctx().content_rect().width() < 760.0;
                    let side = self.show_side.unwrap_or(true);
                    if ui.selectable_label(side, "≡").on_hover_text("Mostra/nascondi il pannello laterale").clicked() {
                        self.show_side = Some(!side);
                    }
                    if ui.selectable_label(self.mode == Mode::Simulation, if narrow { "⏱" } else { "⏱ Simulazione" }).on_hover_text("Simulazione").clicked() {
                        self.set_mode(Mode::Simulation);
                    }
                    if ui.selectable_label(self.mode == Mode::Realtime, if narrow { "⚡" } else { "⚡ Tempo reale" }).on_hover_text("Tempo reale").clicked() {
                        self.set_mode(Mode::Realtime);
                    }
                });
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status").exact_size(24.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(&self.status);
                if ui.ctx().content_rect().width() < 900.0 {
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "{} dispositivi · {} cavi · zoom {:.0}% · tick {}",
                        self.net.devices.len(),
                        self.net.links.len(),
                        self.zoom * 100.0,
                        self.net.tick
                    ));
                });
            });
        });
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_about;
        egui::Window::new("Informazioni").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(RichText::new("NetPackeT — NPT easy").strong().size(18.0));
            ui.label(format!("Versione {}", env!("CARGO_PKG_VERSION")));
            ui.label("Simulatore di reti didattico per Linux, Windows, macOS, Android e web.");
        });
        self.show_about = open;
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new("Guida rapida").open(&mut open).default_width(460.0).show(ctx, |ui| {
            ui.label(RichText::new("Costruire la rete").strong());
            ui.label("• Scegli un dispositivo nella colonna di sinistra e clicca sull'area di lavoro.");
            ui.label("• Strumento 🔌 Cavo: clicca due dispositivi e scegli le porte.");
            ui.label("• Doppio clic su un dispositivo: finestra con Config, CLI (router/switch), Desktop (PC) e Servizi (server).");
            ui.add_space(6.0);
            ui.label(RichText::new("Verificare").strong());
            ui.label("• Strumento ✉ PDU: clicca sorgente e destinazione per inviare un ping.");
            ui.label("• Desktop → Prompt dei comandi: ping, tracert, ipconfig, arp -a, nslookup.");
            ui.label("• Modalità ⏱ Simulazione: i pacchetti si muovono passo passo; clicca un evento per vederne i livelli OSI.");
            ui.add_space(6.0);
            ui.label(RichText::new("Scorciatoie").strong());
            ui.label("Canc elimina · Esc annulla lo strumento · Ctrl+rotella zoom · trascina lo sfondo per spostare la vista");
        });
        self.show_help = open;
    }

    fn sim_animate(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Simulation || !self.sim_playing {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.sim_progress += dt * self.sim_speed;
        if self.sim_progress >= 1.0 {
            self.sim_progress = 0.0;
            self.net.step();
            if self.net.is_idle() {
                self.sim_playing = false;
                self.status = "Simulazione completata".into();
            }
        }
        ctx.request_repaint();
    }
}
