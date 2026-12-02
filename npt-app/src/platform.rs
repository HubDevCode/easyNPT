//! Funzioni che dipendono dalla piattaforma: apertura/salvataggio dei file e schermo intero.
//!
//! - Desktop (Linux, Windows, macOS): finestre di dialogo native (rfd).
//! - Web: selettore di file del browser per aprire, download per salvare.
//! - Android: i progetti vengono salvati nella memoria interna dell'app
//!   (l'interfaccia mostra un elenco dei file salvati).

use eframe::egui;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::mpsc::Sender;

/// Un file aperto dall'utente.
pub struct Loaded {
    pub name: String,
    pub text: String,
    pub path: Option<PathBuf>,
}

/// Esito di un salvataggio: nome mostrato e (dove esiste) percorso.
pub struct Saved {
    pub name: String,
    pub path: Option<PathBuf>,
}


// ----------------------------------------------------------------------
// Desktop
// ----------------------------------------------------------------------

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn pick_open(tx: Sender<Result<Loaded, String>>) {
    if let Some(p) = rfd::FileDialog::new().add_filter("NetPackeT", &["npt"]).pick_file() {
        let _ = tx.send(read_path(p));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn read_path(p: PathBuf) -> Result<Loaded, String> {
    let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Loaded { name, text, path: Some(p) })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn save(text: &str, current: Option<&std::path::Path>, save_as: bool) -> Result<Option<Saved>, String> {
    let path = match (current, save_as) {
        (Some(p), false) => Some(p.to_path_buf()),
        _ => rfd::FileDialog::new()
            .add_filter("NetPackeT", &["npt"])
            .set_file_name("rete.npt")
            .save_file()
            .map(|p| if p.extension().is_none() { p.with_extension("npt") } else { p }),
    };
    let Some(path) = path else { return Ok(None) };
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(Some(Saved { name: path.display().to_string(), path: Some(path) }))
}

// ----------------------------------------------------------------------
// Android: memoria interna dell'app
// ----------------------------------------------------------------------

#[cfg(target_os = "android")]
pub static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Cartella dei progetti salvati (solo Android).
#[cfg(target_os = "android")]
pub fn data_dir() -> PathBuf {
    let d = DATA_DIR.get().cloned().unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Progetti `.npt` presenti nella memoria dell'app.
#[cfg(target_os = "android")]
pub fn list_saved() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(data_dir())
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "npt")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

#[cfg(target_os = "android")]
pub fn save_named(text: &str, name: &str) -> Result<Saved, String> {
    let clean: String = name.trim().chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect();
    let clean = if clean.trim().is_empty() { "rete".to_string() } else { clean.trim().to_string() };
    let path = data_dir().join(format!("{clean}.npt"));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(Saved { name: format!("{clean}.npt"), path: Some(path) })
}

// ----------------------------------------------------------------------
// Web
// ----------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
pub fn pick_open(tx: Sender<Result<Loaded, String>>) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(f) = rfd::AsyncFileDialog::new().add_filter("NetPackeT", &["npt"]).pick_file().await {
            let bytes = f.read().await;
            let res = String::from_utf8(bytes).map(|text| Loaded { name: f.file_name(), text, path: None }).map_err(|e| e.to_string());
            let _ = tx.send(res);
        }
    });
}

/// Sul web "Salva" scarica il file nella cartella Download del browser.
#[cfg(target_arch = "wasm32")]
pub fn download(text: &str, name: &str) -> Result<Saved, String> {
    use wasm_bindgen::JsCast;
    let err = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let window = web_sys::window().ok_or("nessuna finestra")?;
    let document = window.document().ok_or("nessun documento")?;
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(text));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/json");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts).map_err(err)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(err)?;
    let a: web_sys::HtmlAnchorElement = document.create_element("a").map_err(err)?.dyn_into().map_err(|_| "elemento non valido")?;
    a.set_href(&url);
    a.set_download(name);
    // Firefox e Safari scaricano solo da un link inserito nella pagina; l'URL si libera
    // più tardi, altrimenti il download può essere annullato.
    let body = document.body().ok_or("nessun body")?;
    let _ = body.append_child(&a);
    a.click();
    a.remove();
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000);
    Ok(Saved { name: name.to_string(), path: None })
}

/// Comunica alla pagina se ci sono modifiche non salvate (index.html avvisa prima di chiudere la scheda).
#[cfg(target_arch = "wasm32")]
pub fn set_dirty_flag(dirty: bool) {
    thread_local! {
        static LAST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }
    if LAST.with(|l| l.replace(Some(dirty))) == Some(dirty) {
        return;
    }
    if let Some(w) = web_sys::window() {
        let _ = js_sys::Reflect::set(&w, &"nptModificato".into(), &dirty.into());
    }
}

// ----------------------------------------------------------------------
// Schermo intero
// ----------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
pub fn toggle_fullscreen(ctx: &egui::Context) {
    let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
}

#[cfg(target_arch = "wasm32")]
pub fn toggle_fullscreen(_ctx: &egui::Context) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if doc.fullscreen_element().is_some() {
        doc.exit_fullscreen();
    } else if let Some(el) = doc.document_element() {
        let _ = el.request_fullscreen();
    }
}
