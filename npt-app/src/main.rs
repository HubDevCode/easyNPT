//! Avvio dell'applicazione desktop (Linux, Windows, macOS).

// Su Windows nessuna finestra di console accanto all'applicazione.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use eframe::egui;
    use npt_app::{setup, NptApp, Root};

    let mut app = NptApp::new();
    if let Some(path) = std::env::args_os().nth(1) {
        app.open_path(path.into());
    }
    // Per i test: NPT_APRI=Router0,PC0 apre le finestre di quei dispositivi all'avvio.
    if let Ok(list) = std::env::var("NPT_APRI") {
        for name in list.split(',') {
            app.open_window_by_name(name.trim());
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NPT easy")
            .with_app_id("netpacket")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "NPT easy",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Root(app)))
        }),
    )
}

/// Sul web l'avvio è `npt_app::start_web`, chiamato dal modulo JavaScript.
#[cfg(target_arch = "wasm32")]
fn main() {}
