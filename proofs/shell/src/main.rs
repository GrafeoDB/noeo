//! Proof: the prototype in a Tauri window, with a tray icon and an encrypted Grafeo file in the same process.
//! `shell <data folder>` prints one line of measurements and stops. With `stay` behind it, the window stays open.
#![cfg_attr(not(debug_assertions), windows_subsystem = "console")]
use grafeo::{Config, EncryptionConfig, GrafeoDB, KeyChain, Value};
use std::{path::PathBuf, sync::Arc, time::Instant};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, tray::TrayIconBuilder};

struct Store(GrafeoDB);
struct Run {
    start: Instant,
    stay: bool,
}

/// Counts pictures per second in the real page, on the start screen and in the graph.
const MEASURE: &str = r#"addEventListener("load", async () => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const rate = () => new Promise((r) => { const gaps = []; let last = performance.now(); const t0 = last, f = (t) => { gaps.push(t - last); last = t; t - t0 < 3000 ? requestAnimationFrame(f) : (gaps.sort((a, b) => a - b), r({ fps: Math.round(gaps.length / ((t - t0) / 1000)), slowest5pct_ms: +gaps[Math.floor(gaps.length * 0.95)].toFixed(1) })); }; requestAnimationFrame(f); });
  const errors = []; addEventListener("error", (e) => errors.push(e.message)); addEventListener("securitypolicyviolation", (e) => errors.push("csp " + e.violatedDirective + " " + e.blockedURI));
  const invoke = window.__TAURI__.core.invoke, ready = Math.round(performance.now());
  await wait(1500); const start = await rate();
  const go = [...document.querySelectorAll("button")].find((b) => /look for/i.test(b.textContent)); go?.click();
  await wait(3000); const graph = await rate();
  const t = performance.now(); for (let i = 0; i < 100; i++) await invoke("count"); const call_ms = +((performance.now() - t) / 100).toFixed(2);
  await invoke("report", { page: { ready_ms: ready, start, graph, went: !!go, call_ms, size: [innerWidth, innerHeight, devicePixelRatio], canvas: document.querySelectorAll("canvas").length, errors } });
});"#;

#[tauri::command]
fn count(store: State<Store>) -> Result<usize, String> {
    store.0.node_count().map_err(|e| e.to_string())
}

#[tauri::command]
fn report(app: AppHandle, run: State<Run>, page: serde_json::Value) {
    println!(
        "{}",
        serde_json::json!({ "since_start_ms": run.start.elapsed().as_millis() as u64, "things": app.state::<Store>().0.node_count().ok(), "page": page })
    );
    if !run.stay {
        app.exit(0);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("give a data folder")?);
    std::fs::create_dir_all(&folder)?;
    let folder = std::path::absolute(folder)?;
    let key = EncryptionConfig::new(Arc::new(KeyChain::new([19; 32])));
    let db = GrafeoDB::with_config(
        Config::persistent(folder.join("proof.grafeo")).with_encryption(key),
    )?;
    if db.node_count()? == 0 {
        db.create_node_with_props(&["Thing"], [("text", Value::from("made up"))])?;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| { if let Some(w) = app.get_webview_window("main") { let _ = w.set_focus(); } }))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(Store(db))
        .manage(Run { start, stay: std::env::args().any(|a| a == "stay") })
        .invoke_handler(tauri::generate_handler![count, report])
        .setup(move |app| {
            TrayIconBuilder::new().icon(app.default_window_icon().ok_or("no icon")?.clone()).tooltip("noeo proof").build(app)?;
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("noeo proof").inner_size(1300.0, 850.0).focused(false).data_directory(folder.join("webview"))
                // Another window on top must not slow the measurement down
                .additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion")
                .initialization_script(MEASURE).build()?;
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
