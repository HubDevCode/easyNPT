//! Palette degli strumenti e area di lavoro.

use crate::app::{Mode, NptApp, Selection, Tool, ACCENT, LINK_DOWN, LINK_UP, SELECT};
use crate::icons::{self, ICON_SIZE};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use npt_core::device::{short_iface_name, WIFI_RANGE};
use npt_core::sim::{CableKind, Note};
use npt_core::{DeviceId, DeviceKind, Endpoint, LinkId};

const GRID: Color32 = Color32::from_rgb(228, 232, 238);

impl NptApp {
    // ------------------------------------------------------------------
    // Palette degli strumenti: colonna a sinistra, oppure barra orizzontale
    // in basso sugli schermi in verticale (telefoni Android e web mobile).
    // ------------------------------------------------------------------

    const TOOLS: [(Tool, &'static str, &'static str, &'static str); 5] = [
        (Tool::Select, "🖱", "Seleziona", "Seleziona"),
        (Tool::Cable, "🔌", "Cavo", "Cavo"),
        (Tool::Pdu, "✉", "PDU semplice", "PDU"),
        (Tool::Note, "🗒", "Nota", "Nota"),
        (Tool::Delete, "🗑", "Elimina", "Elimina"),
    ];

    const GROUPS: [(&'static str, [DeviceKind; 4]); 2] = [
        ("Dispositivi di rete", [DeviceKind::Router, DeviceKind::Switch, DeviceKind::Hub, DeviceKind::AccessPoint]),
        ("Dispositivi finali", [DeviceKind::Pc, DeviceKind::Laptop, DeviceKind::Server, DeviceKind::Smartphone]),
    ];

    pub fn tools_panel(&mut self, ui: &mut egui::Ui) {
        if self.tools_at_bottom(ui.ctx()) {
            self.bottom_tools(ui);
        } else {
            self.left_tools(ui);
        }
    }

    /// Schermo stretto e in verticale: la palette va in basso, in orizzontale.
    pub fn tools_at_bottom(&self, ctx: &egui::Context) -> bool {
        let r = ctx.content_rect();
        r.height() > r.width() && r.width() < 900.0
    }

    fn left_tools(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("tools").resizable(false).exact_size(138.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Strumenti").strong());
                for (tool, icon, label, _) in Self::TOOLS {
                    if ui.add_sized([126.0, 24.0], egui::Button::selectable(self.tool == tool, format!("{icon} {label}"))).clicked() {
                        self.set_tool(tool);
                    }
                }
                for (title, kinds) in Self::GROUPS {
                    ui.separator();
                    ui.label(RichText::new(title).strong());
                    for kind in kinds {
                        self.palette_item(ui, kind);
                    }
                }
            });
        });
    }

    fn bottom_tools(&mut self, ui: &mut egui::Ui) {
        // Altezza fissa e una sola riga di elementi (niente layout annidati): il contenuto
        // non può uscire dal pannello, altrimenti l'area di lavoro gli disegnerebbe sopra.
        const ITEM: Vec2 = Vec2::new(56.0, 64.0);
        let frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(6, 4));
        egui::Panel::bottom("tools-bottom").resizable(false).frame(frame).exact_size(ITEM.y + 8.0).show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .max_height(ITEM.y)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                        for (n, (tool, icon, _, short)) in Self::TOOLS.into_iter().enumerate() {
                            let draw = |p: &egui::Painter, c: Pos2| {
                                p.text(c, Align2::CENTER_CENTER, icon, FontId::proportional(20.0), Color32::from_gray(60));
                            };
                            self.bottom_item(ui, (n == 0).then_some("Strumenti"), self.tool == tool, draw, short, tool);
                        }
                        for (title, kinds) in Self::GROUPS {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, ITEM.y), Sense::hover());
                            ui.painter().vline(r.center().x, r.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
                            for (n, kind) in kinds.into_iter().enumerate() {
                                let selected = self.tool == Tool::Place(kind);
                                let draw = |p: &egui::Painter, c: Pos2| icons::draw_device(p, c, kind, 0.46);
                                let next = if selected { Tool::Select } else { Tool::Place(kind) };
                                self.bottom_item(ui, (n == 0).then_some(title), selected, draw, kind.label(), next);
                            }
                        }
                        ui.add_space(6.0);
                    });
                });
        });
    }

    /// Elemento della barra in basso: titolo del gruppo (solo sul primo), poi un pulsante
    /// con il disegno e un'etichetta piccola sotto.
    fn bottom_item(&mut self, ui: &mut egui::Ui, title: Option<&str>, selected: bool, draw: impl FnOnce(&egui::Painter, Pos2), label: &str, tool: Tool) {
        let (cell, resp) = ui.allocate_exact_size(Vec2::new(56.0, 64.0), Sense::click());
        if let Some(t) = title {
            ui.painter().text(cell.left_top(), Align2::LEFT_TOP, t, FontId::proportional(11.0), ui.visuals().strong_text_color());
        }
        let rect = Rect::from_min_max(cell.left_top() + Vec2::new(0.0, 14.0), cell.right_bottom());
        let bg = if selected {
            Color32::from_rgb(255, 236, 200)
        } else if resp.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 6.0, bg);
        draw(ui.painter(), rect.center() - Vec2::new(0.0, 7.0));
        let text_color = if selected { Color32::BLACK } else { ui.visuals().text_color() };
        ui.painter().text(rect.center_bottom() - Vec2::new(0.0, 2.0), Align2::CENTER_BOTTOM, label, FontId::proportional(10.5), text_color);
        if resp.clicked() {
            self.set_tool(tool);
        }
    }

    fn palette_item(&mut self, ui: &mut egui::Ui, kind: DeviceKind) {
        let selected = self.tool == Tool::Place(kind);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(126.0, 54.0), Sense::click());
        let bg = if selected {
            Color32::from_rgb(255, 236, 200)
        } else if resp.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 4.0, bg);
        icons::draw_device(ui.painter(), rect.center() - Vec2::new(0.0, 8.0), kind, 0.58);
        let text_color = if selected { Color32::BLACK } else { ui.visuals().text_color() };
        ui.painter().text(
            rect.center_bottom() - Vec2::new(0.0, 3.0),
            Align2::CENTER_BOTTOM,
            format!("{} ({})", kind.label(), kind.model()),
            FontId::proportional(11.0),
            text_color,
        );
        if resp.clicked() {
            self.set_tool(if selected { Tool::Select } else { Tool::Place(kind) });
        }
    }

    // ------------------------------------------------------------------
    // Area di lavoro
    // ------------------------------------------------------------------

    fn to_screen(&self, origin: Pos2, p: [f32; 2]) -> Pos2 {
        origin + self.pan + Vec2::new(p[0], p[1]) * self.zoom
    }

    fn to_world(&self, origin: Pos2, p: Pos2) -> [f32; 2] {
        let w = (p - origin - self.pan) / self.zoom;
        [w.x, w.y]
    }

    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let bg = ui.interact(rect, ui.scope_id().with("canvas-bg"), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let origin = rect.min;
        let z = self.zoom;

        // Zoom con Ctrl+rotella o con due dita (touch), centrato sul puntatore.
        if bg.hovered() || ui.rect_contains_pointer(rect) {
            let (scroll, ctrl, pointer, pinch) =
                ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.command, i.pointer.hover_pos(), i.zoom_delta()));
            let factor = if pinch != 1.0 {
                pinch
            } else if ctrl && scroll != 0.0 {
                1.0 + scroll * 0.0015
            } else {
                1.0
            };
            if factor != 1.0 {
                let p = pointer.unwrap_or(rect.center());
                let before = self.to_world(origin, p);
                self.zoom = (self.zoom * factor).clamp(0.3, 3.0);
                let after = self.to_screen(origin, before);
                self.pan += p - after;
            }
        }

        // Griglia.
        let step = 40.0 * z;
        let off = Vec2::new(self.pan.x.rem_euclid(step), self.pan.y.rem_euclid(step));
        let mut x = rect.left() + off.x;
        while x < rect.right() {
            painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, GRID));
            x += step;
        }
        let mut y = rect.top() + off.y;
        while y < rect.bottom() {
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, GRID));
            y += step;
        }

        // Note.
        let mut note_clicked = None;
        let mut note_drag: Option<(usize, Vec2)> = None;
        for (i, note) in self.net.notes.iter().enumerate() {
            let p = self.to_screen(origin, note.pos);
            let galley = painter.layout(note.text.clone(), FontId::proportional(13.0 * z), Color32::from_gray(30), 260.0 * z);
            let r = Rect::from_min_size(p, galley.size() + Vec2::splat(12.0 * z));
            let selected = self.selection == Some(Selection::Note(i));
            painter.rect_filled(r, 3.0, Color32::from_rgb(255, 248, 196));
            painter.rect_stroke(
                r,
                3.0,
                Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { SELECT } else { Color32::from_rgb(220, 200, 120) }),
                egui::StrokeKind::Middle,
            );
            painter.galley(p + Vec2::splat(6.0 * z), galley, Color32::BLACK);
            let resp = ui.interact(r, ui.scope_id().with(("note", i)), Sense::click_and_drag());
            if resp.clicked() {
                note_clicked = Some(i);
            }
            if resp.dragged() && self.tool == Tool::Select {
                note_drag = Some((i, resp.drag_delta() / z));
            }
        }
        if let Some((i, d)) = note_drag {
            self.net.notes[i].pos[0] += d.x;
            self.net.notes[i].pos[1] += d.y;
            self.dirty = true;
        }

        // Copertura e associazioni Wi-Fi.
        for dev in self.net.devices.values() {
            let c = self.to_screen(origin, dev.pos);
            if dev.kind == DeviceKind::AccessPoint {
                let selected = self.selection == Some(Selection::Device(dev.id));
                let alpha = if selected { 40 } else { 14 };
                painter.circle(
                    c,
                    WIFI_RANGE * z,
                    Color32::from_rgba_unmultiplied(70, 150, 230, alpha),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 150, 230, alpha * 3)),
                );
            }
            if let Some(ap) = dev.state.assoc.and_then(|a| self.net.device(a)) {
                let pa = self.to_screen(origin, ap.pos);
                painter.extend(Shape::dashed_line(&[c, pa], Stroke::new(1.5 * z.sqrt(), Color32::from_rgb(70, 150, 230)), 4.0 * z, 4.0 * z));
            }
        }

        // Cavi.
        let mut link_segments: Vec<(LinkId, Pos2, Pos2)> = Vec::new();
        for link in self.net.links.values() {
            let (Some(da), Some(db)) = (self.net.device(link.a.device), self.net.device(link.b.device)) else { continue };
            let pa = self.to_screen(origin, da.pos);
            let pb = self.to_screen(origin, db.pos);
            link_segments.push((link.id, pa, pb));
            let selected = self.selection == Some(Selection::Link(link.id));
            let base = match link.cable {
                CableKind::Serial => SERIAL,
                CableKind::Fiber => FIBER,
                _ => Color32::from_rgb(60, 60, 70),
            };
            let color = if selected { SELECT } else { base };
            let stroke = Stroke::new(if selected { 3.5 } else { 2.0 } * z.sqrt(), color);
            match link.cable {
                CableKind::CopperCross => painter.extend(Shape::dashed_line(&[pa, pb], stroke, 8.0 * z, 5.0 * z)),
                CableKind::Serial => {
                    let stroke = Stroke::new(if selected { 3.5 } else { 2.5 } * z.sqrt(), color);
                    painter.add(Shape::line(lightning(pa, pb, z), stroke));
                }
                _ => {
                    painter.line_segment([pa, pb], stroke);
                }
            }
            for (ep, from, to) in [(link.a, pa, pb), (link.b, pb, pa)] {
                let dev = self.net.device(ep.device).unwrap();
                let ifc = &dev.interfaces[ep.iface];
                let dir = (to - from).normalized();
                let half_w = (ICON_SIZE.x / 2.0 + 6.0) * z;
                let half_h = if dir.y > 0.0 { ICON_SIZE.y / 2.0 + 38.0 } else { ICON_SIZE.y / 2.0 + 6.0 } * z;
                let exit = (half_w / dir.x.abs().max(1e-3)).min(half_h / dir.y.abs().max(1e-3));
                let d_light = (exit + 6.0 * z).min((to - from).length() * 0.35);
                let light = from + dir * d_light;
                let (_, proto) = self.net.port_status(ep);
                let color = if proto != "up" {
                    LINK_DOWN
                } else if self.net.port_blocked(ep) {
                    // Porta bloccata dallo Spanning Tree.
                    Color32::from_rgb(240, 150, 30)
                } else {
                    LINK_UP
                };
                painter.circle_filled(light, 5.0 * z.sqrt(), color);
                let perp = Vec2::new(-dir.y, dir.x);
                let perp = if perp.y > 0.0 { -perp } else { perp };
                if z > 0.55 {
                    painter.text(
                        light + dir * 14.0 * z + perp * 11.0 * z,
                        Align2::CENTER_CENTER,
                        short_iface_name(&ifc.name),
                        FontId::proportional(10.0 * z.max(0.8)),
                        Color32::from_gray(90),
                    );
                }
            }
        }

        // Pacchetti in transito (simulazione).
        if self.mode == Mode::Simulation {
            for f in &self.net.in_flight {
                let (Some(a), Some(b)) = (self.net.device(f.from.device), self.net.device(f.to.device)) else { continue };
                let pa = self.to_screen(origin, a.pos);
                let pb = self.to_screen(origin, b.pos);
                let p = pa + (pb - pa) * self.sim_progress.clamp(0.0, 1.0);
                let color = crate::app::proto_color(f.frame.protocol());
                let env = Rect::from_center_size(p, Vec2::new(22.0, 15.0) * z.max(0.7));
                painter.rect_filled(env, 2.0, color);
                painter.rect_stroke(env, 2.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Middle);
                painter.line_segment([env.left_top(), env.center()], Stroke::new(1.0, Color32::BLACK));
                painter.line_segment([env.right_top(), env.center()], Stroke::new(1.0, Color32::BLACK));
            }
        }

        // Dispositivi.
        let ids: Vec<DeviceId> = self.net.devices.keys().copied().collect();
        let mut clicked = None;
        let mut double = None;
        for id in ids {
            let dev = self.net.device(id).unwrap();
            let center = self.to_screen(origin, dev.pos);
            let hit = Rect::from_center_size(center, (ICON_SIZE + Vec2::splat(8.0)) * z);
            let resp = ui.interact(hit, ui.scope_id().with(("device", id)), Sense::click_and_drag());
            let highlighted = self.selection == Some(Selection::Device(id))
                || self.cable_from == Some(id)
                || self.pdu_from == Some(id);
            if highlighted || resp.hovered() {
                let c = if highlighted { SELECT } else { Color32::from_gray(180) };
                painter.rect_stroke(hit, 6.0, Stroke::new(2.0, c), egui::StrokeKind::Middle);
            }
            icons::draw_device(&painter, center, dev.kind, z);
            painter.text(
                hit.center_bottom() + Vec2::new(0.0, 2.0),
                Align2::CENTER_TOP,
                &dev.name,
                FontId::proportional(13.0 * z.max(0.7)),
                Color32::from_gray(20),
            );
            if let Some(ip) = dev.primary_ip().filter(|_| z > 0.55) {
                painter.text(
                    hit.center_bottom() + Vec2::new(0.0, 17.0 * z.max(0.7)),
                    Align2::CENTER_TOP,
                    ip.to_string(),
                    FontId::proportional(10.5 * z.max(0.8)),
                    Color32::from_gray(90),
                );
            }
            if resp.dragged() && matches!(self.tool, Tool::Select | Tool::Place(_)) {
                let d = resp.drag_delta() / z;
                let dev = self.net.device_mut(id).unwrap();
                dev.pos[0] += d.x;
                dev.pos[1] += d.y;
                self.dirty = true;
            }
            if resp.double_clicked() {
                double = Some(id);
            } else if resp.clicked() {
                clicked = Some(id);
            }
            if self.tool == Tool::Select {
                let tip = self.device_tooltip(id);
                resp.on_hover_text(tip);
            }
        }
        if let Some(id) = double {
            self.selection = Some(Selection::Device(id));
            self.open_window(id);
        } else if let Some(id) = clicked {
            self.on_device_click(id);
        }
        if let Some(i) = note_clicked {
            match self.tool {
                Tool::Delete => self.delete_note(i),
                _ => self.selection = Some(Selection::Note(i)),
            }
        }

        // Anteprima di cavo o PDU in corso.
        if let (Some(from), Some(pointer)) = (self.cable_from.or(self.pdu_from), ui.ctx().pointer_hover_pos()) {
            if let Some(d) = self.net.device(from) {
                let p = self.to_screen(origin, d.pos);
                let c = if self.pdu_from.is_some() { ACCENT } else { SELECT };
                painter.extend(Shape::dashed_line(&[p, pointer], Stroke::new(2.0, c), 6.0, 4.0));
            }
        }

        // Interazioni con lo sfondo.
        if (bg.dragged() && self.tool == Tool::Select) || bg.dragged_by(egui::PointerButton::Middle) {
            self.pan += bg.drag_delta();
        }
        if bg.clicked() && note_clicked.is_none() {
            if let Some(pos) = bg.interact_pointer_pos() {
                let world = self.to_world(origin, pos);
                let link_hit =
                    link_segments.iter().find(|(_, a, b)| dist_to_segment(pos, *a, *b) < 6.0).map(|(id, ..)| *id);
                match self.tool {
                    Tool::Place(kind) => {
                        let id = self.net.add_device(kind, world);
                        self.dirty = true;
                        self.selection = Some(Selection::Device(id));
                        self.status = format!("Aggiunto {}. Doppio clic per configurarlo.", self.net.device_name(id));
                    }
                    Tool::Delete => {
                        if let Some(l) = link_hit {
                            self.delete_link(l);
                        }
                    }
                    Tool::Note => {
                        self.net.notes.push(Note { pos: world, text: "Nuova nota".into() });
                        self.selection = Some(Selection::Note(self.net.notes.len() - 1));
                        self.dirty = true;
                        self.set_tool(Tool::Select);
                        self.side_tab = crate::app::SideTab::Info;
                    }
                    Tool::Cable | Tool::Pdu => {
                        self.cable_from = None;
                        self.pdu_from = None;
                    }
                    Tool::Select => self.selection = link_hit.map(Selection::Link),
                }
            }
        }

        if self.net.devices.is_empty() {
            let text = if self.tools_at_bottom(ui.ctx()) {
                "Scegli un dispositivo nella barra in basso\ne tocca qui per aggiungerlo.\nPoi usa lo strumento 🔌 Cavo per collegarli.\nDoppio tocco su un dispositivo\nper configurarlo."
            } else {
                "Scegli un dispositivo a sinistra e clicca qui per aggiungerlo.\nPoi usa lo strumento 🔌 Cavo per collegarli.\nDoppio clic su un dispositivo per configurarlo."
            };
            let size = if rect.width() < 520.0 { 14.0 } else { 16.0 };
            let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), Color32::from_gray(140), rect.width() - 24.0);
            job.halign = egui::Align::Center;
            let galley = painter.layout_job(job);
            let h = galley.size().y;
            painter.galley(Pos2::new(rect.center().x, rect.center().y - h / 2.0), galley, Color32::from_gray(140));
        }
    }

    fn device_tooltip(&self, id: DeviceId) -> String {
        let dev = self.net.device(id).unwrap();
        let mut s = format!("{} — {} ({})", dev.name, dev.kind.label(), dev.kind.model());
        for (i, ifc) in dev.interfaces.iter().enumerate() {
            if ifc.link.is_none() && ifc.ip.is_none() {
                continue;
            }
            let peer = self
                .net
                .peer_of(Endpoint { device: id, iface: i })
                .map(|(d, p)| self.net.endpoint_label(Endpoint { device: d, iface: p }))
                .unwrap_or_else(|| "—".into());
            let ip = ifc.ip.map(|c| c.to_string()).unwrap_or_default();
            let state = if ifc.enabled { "" } else { " [spenta]" };
            s.push_str(&format!("\n{} {ip}{state} ↔ {peer}", short_iface_name(&ifc.name)));
        }
        if let Some(gw) = dev.gateway {
            s.push_str(&format!("\nGateway: {gw}"));
        }
        s.push_str("\n\nDoppio clic per aprire");
        s
    }

    fn on_device_click(&mut self, id: DeviceId) {
        match self.tool {
            Tool::Select | Tool::Place(_) | Tool::Note => {
                self.selection = Some(Selection::Device(id));
            }
            Tool::Delete => self.delete_device(id),
            Tool::Pdu => match self.pdu_from {
                None => {
                    if !self.net.device(id).unwrap().kind.has_ip() {
                        self.status = "Un hub non può inviare pacchetti".into();
                    } else {
                        self.pdu_from = Some(id);
                        self.status = format!("PDU da {}: clicca la destinazione", self.net.device_name(id));
                    }
                }
                Some(a) if a == id => self.pdu_from = None,
                Some(a) => {
                    self.pdu_from = None;
                    self.send_pdu(a, id);
                }
            },
            Tool::Cable => match self.cable_from {
                None => {
                    let d = self.net.device(id).unwrap();
                    if d.kind == DeviceKind::Smartphone {
                        self.status = "Lo smartphone si collega solo via Wi-Fi: mettilo vicino a un access point".into();
                    } else if d.first_free_iface().is_none() {
                        self.status = format!("{} non ha porte libere", self.net.device_name(id));
                    } else {
                        self.cable_from = Some(id);
                        self.status = format!("Cavo da {}: clicca il secondo dispositivo", self.net.device_name(id));
                    }
                }
                Some(a) if a == id => self.cable_from = None,
                Some(a) => {
                    self.cable_from = None;
                    let (Some(da), Some(db)) = (self.net.device(a), self.net.device(id)) else { return };
                    let ia = da.free_iface_for(db.kind);
                    let ib = db.free_iface_for(da.kind);
                    match (ia, ib) {
                        (Some(ia), Some(ib)) => self.port_dialog = Some(crate::app::PortDialog { a, b: id, ia, ib, cable: None }),
                        _ => self.status = format!("{} non ha porte libere", self.net.device_name(id)),
                    }
                }
            },
        }
    }

    pub fn port_dialog_window(&mut self, ctx: &egui::Context) {
        // Se nel frattempo un dispositivo o una porta sono spariti, la finestra si chiude.
        let valid = self.port_dialog.as_ref().is_some_and(|d| {
            let ok = |dev: DeviceId, i: usize| self.net.device(dev).is_some_and(|x| i < x.interfaces.len());
            ok(d.a, d.ia) && ok(d.b, d.ib)
        });
        if !valid {
            self.port_dialog = None;
            return;
        }
        let Some(dlg) = &mut self.port_dialog else { return };
        // Invio ed Esc valgono solo se nessun campo di testo (es. una CLI aperta) ha il focus.
        let keys_free = !ctx.egui_wants_keyboard_input();
        let mut action: Option<bool> = None;
        egui::Window::new("Collega con un cavo")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let auto = self.net.auto_cable(Endpoint { device: dlg.a, iface: dlg.ia }, Endpoint { device: dlg.b, iface: dlg.ib });
                ui.horizontal(|ui| {
                    ui.label("Cavo:");
                    let text = match dlg.cable {
                        None => format!("Automatico ({})", auto.label()),
                        Some(c) => c.label().to_string(),
                    };
                    let before = dlg.cable;
                    egui::ComboBox::from_id_salt("cable-kind").selected_text(text).width(220.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut dlg.cable, None, format!("Automatico ({})", auto.label()));
                        for c in CableKind::ALL {
                            ui.selectable_value(&mut dlg.cable, Some(c), c.label());
                        }
                    });
                    if dlg.cable != before {
                        // Sceglie porte adatte al cavo: seriali per la dorsale, Gigabit per la fibra.
                        for (dev_id, sel) in [(dlg.a, &mut dlg.ia), (dlg.b, &mut dlg.ib)] {
                            let dev = self.net.device(dev_id).unwrap();
                            let fits = |i: &npt_core::Interface| match dlg.cable {
                                Some(CableKind::Serial) => i.is_serial(),
                                Some(CableKind::Fiber) => i.is_gigabit(),
                                Some(_) => !i.is_serial(),
                                None => true,
                            };
                            if !fits(&dev.interfaces[*sel]) {
                                if let Some((i, _)) = npt_core::device::free_ports(dev).into_iter().find(|(i, _)| fits(&dev.interfaces[*i])) {
                                    *sel = i;
                                }
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                egui::Grid::new("ports").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    for (dev_id, sel) in [(dlg.a, &mut dlg.ia), (dlg.b, &mut dlg.ib)] {
                        let dev = self.net.device(dev_id).unwrap();
                        ui.label(RichText::new(&dev.name).strong());
                        egui::ComboBox::from_id_salt(("port", dev_id))
                            .selected_text(dev.interfaces[*sel].name.clone())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for (i, name) in npt_core::device::free_ports(dev) {
                                    ui.selectable_value(sel, i, name);
                                }
                            });
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Collega").clicked() || (keys_free && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        action = Some(true);
                    }
                    if ui.button("Annulla").clicked() || (keys_free && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                        action = Some(false);
                    }
                });
            });
        match action {
            Some(true) => {
                let a = Endpoint { device: dlg.a, iface: dlg.ia };
                let b = Endpoint { device: dlg.b, iface: dlg.ib };
                match self.net.connect_with(a, b, dlg.cable) {
                    Ok(_) => {
                        self.status = format!("Collegato {} ↔ {}", self.net.endpoint_label(a), self.net.endpoint_label(b));
                        self.dirty = true;
                    }
                    Err(e) => self.status = format!("Errore: {e}"),
                }
                self.port_dialog = None;
            }
            Some(false) => self.port_dialog = None,
            None => {}
        }
    }
}

const SERIAL: Color32 = Color32::from_rgb(215, 30, 30);
const FIBER: Color32 = Color32::from_rgb(245, 130, 20);

/// Percorso del cavo seriale: una linea con un fulmine a zig-zag al centro.
fn lightning(a: Pos2, b: Pos2, z: f32) -> Vec<Pos2> {
    let len = (b - a).length();
    if len < 1.0 {
        return vec![a, b];
    }
    let dir = (b - a) / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let m = a + (b - a) * 0.5;
    let h = (14.0 * z).min(len * 0.18);
    let w = 9.0 * z;
    vec![a, m - dir * h, m + perp * w + dir * h * 0.25, m - perp * w - dir * h * 0.25, m + dir * h, b]
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 == 0.0 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}
