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

/// Avvio nel browser (WebAssembly): chiamata automaticamente da `init()` in index.html.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start_web() {
    use eframe::wasm_bindgen::JsCast as _;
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

/// Avvio su Android (NativeActivity).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("npt-easy"));
    std::panic::set_hook(Box::new(|p| log::error!("panic: {p}")));
    if let Some(dir) = app.internal_data_path() {
        let _ = platform::DATA_DIR.set(dir.join("progetti"));
    }
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    let r = eframe::run_native(
        "NPT easy",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Root(NptApp::new())))
        }),
    );
    if let Err(e) = r {
        log::error!("avvio fallito: {e}");
    }
}
