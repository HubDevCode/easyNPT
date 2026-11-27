//! Avvio dell'applicazione desktop (Linux, Windows, macOS) e web (WebAssembly).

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

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;
    use npt_app::{setup, NptApp, Root};

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().expect("window").document().expect("document");
        let canvas = document
            .get_element_by_id("npt_canvas")
            .expect("manca il canvas npt_canvas")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("npt_canvas non è un canvas");
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    setup(&cc.egui_ctx);
                    Ok(Box::new(Root(NptApp::new())))
                }),
            )
            .await;
        // Nasconde la schermata di caricamento (o mostra l'errore).
        if let Some(el) = document.get_element_by_id("loading") {
            match result {
                Ok(()) => el.remove(),
                Err(e) => el.set_inner_html(&format!("<p>Impossibile avviare NPT easy: {e:?}</p>")),
            }
        }
    });
}
