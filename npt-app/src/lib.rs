//! NetPackeT (NPT easy) — simulatore di reti didattico.
//!
//! Stessa interfaccia su desktop (Linux, Windows, macOS), Android e web.

mod app;
mod canvas;
mod devwin;
mod icons;
mod platform;
mod side;

pub use app::NptApp;
use eframe::egui;

/// Reti di esempio incorporate nel programma (menu File → Esempi).
pub const EXAMPLES: &[(&str, &str)] = &[
    ("Due LAN e un router", include_str!("../../esempi/due-lan-un-router.npt")),
    ("RIP: tre router con dorsali seriali", include_str!("../../esempi/rip-tre-router.npt")),
    ("NAT/PAT verso Internet", include_str!("../../esempi/nat-pat.npt")),
    ("Wi-Fi: access point, laptop e smartphone", include_str!("../../esempi/wifi.npt")),
    ("IPv6 con SLAAC", include_str!("../../esempi/ipv6.npt")),
];

pub struct Root(pub NptApp);

impl eframe::App for Root {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}

/// Tema chiaro, caratteri un po' più grandi sugli schermi touch.
pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
}

/// Avvio su Android (NativeActivity).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Some(dir) = app.internal_data_path() {
        let _ = platform::DATA_DIR.set(dir.join("progetti"));
    }
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    let _ = eframe::run_native(
        "NPT easy",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            // Più spazio ai polpastrelli.
            cc.egui_ctx.set_zoom_factor(1.6);
            Ok(Box::new(Root(NptApp::new())))
        }),
    );
}
