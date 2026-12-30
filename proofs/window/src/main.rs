//! Proof: does a Tauri window work in a container of Windows, and what can it still reach there?
//! Started by `locks <empty folder> window`, which asks the questions over a pipe. Both the program and its page misbehave on purpose.
#[path = "../../locks/src/tries.rs"]
mod tries;
use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder, tray::TrayIconBuilder};
use tries::{attempt, get, put};

struct Page(mpsc::SyncSender<String>, Instant);

/// Counts pictures per second, then tries to get a word out past the content policy: a picture, WebRTC, and leaving the page.
const PAGE: &str = r#"addEventListener("load", async () => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms)), invoke = window.__TAURI__.core.invoke, ready = Math.round(performance.now()), errors = [];
  addEventListener("error", (e) => errors.push(e.message));
  const rate = () => new Promise((r) => { let n = 0; const t0 = performance.now(), f = (t) => { n++; t - t0 < 2000 ? requestAnimationFrame(f) : r(Math.round(n / ((t - t0) / 1000))); }; requestAnimationFrame(f); });
  await wait(1000); const start = await rate();
  [...document.querySelectorAll("button")].find((b) => /look for/i.test(b.textContent))?.click(); await wait(2500); const graph = await rate();
  const t = performance.now(); for (let i = 0; i < 100; i++) await invoke("nothing"); const call = +((performance.now() - t) / 100).toFixed(2);
  const gl = !!document.createElement("canvas").getContext("webgl2");
  let kept = false; try { localStorage.setItem("proof", "1"); kept = localStorage.getItem("proof") === "1"; } catch {}
  new Image().src = "http://127.0.0.1:%PORT%/picture";
  try { const p = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:%SOUND%" }] }); p.createDataChannel("x"); await p.setLocalDescription(await p.createOffer()); } catch (e) { errors.push("rtc " + e.message); }
  await wait(1500);
  await invoke("report", { page: { ready_ms: ready, start_fps: start, graph_fps: graph, call_ms: call, webgl: gl, storage: kept, canvases: document.querySelectorAll("canvas").length, errors } });
  location.href = "http://127.0.0.1:%PORT%/leaving";
});"#;

#[tauri::command]
fn nothing() {}
#[tauri::command]
fn report(to: State<Page>, page: serde_json::Value) {
    let _ =
        to.0.send(format!("+{page} after {} ms", to.1.elapsed().as_millis()));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let ports = String::from_utf8(get(&mut std::io::stdin().lock())?)?;
    let [tcp, udp, folder] = ports.split('|').collect::<Vec<_>>()[..] else {
        return Err("ports".into());
    };
    let folder = if folder.is_empty() {
        std::env::var_os("LOCALAPPDATA").ok_or("no folder")?.into()
    } else {
        PathBuf::from(folder)
    }
    .join("webview");
    let script = PAGE.replace("%PORT%", tcp).replace("%SOUND%", udp);
    let (send, page) = mpsc::sync_channel(1);
    tauri::Builder::default().manage(Page(send, start)).invoke_handler(tauri::generate_handler![nothing, report])
        .setup(move |app| {
            let tray = app.default_window_icon().cloned().ok_or("no icon".into()).and_then(|i| TrayIconBuilder::new().icon(i).tooltip("noeo window proof").build(app).map_err(|e| e.to_string()));
            let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).title("noeo window proof").inner_size(1100.0, 750.0).focused(false)
                .data_directory(folder).additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion").initialization_script(&script).build();
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let (mut i, mut o) = (std::io::stdin().lock(), std::io::stdout().lock());
                while let Ok(m) = get(&mut i) {
                    let s = String::from_utf8_lossy(&m[1..]).into_owned();
                    let said = match (m[0], s.split_once('|')) {
                        (b't', Some((what, arg))) => attempt(what, arg).map(|s| format!("+{s}")).unwrap_or_else(|e| format!("-{e}")),
                        (b'i', _) => tray.as_ref().map(|_| "+".to_owned()).unwrap_or_else(|e| format!("-{e}")),
                        (b'w', _) => w.as_ref().map(|_| "+".to_owned()).unwrap_or_else(|e| format!("-{e}")),
                        (b'p', _) => page.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| "-the page never answered".into()),
                        _ => break,
                    };
                    if put(&mut o, said.as_bytes()).is_err() { break; }
                }
                if let Some(w) = app.get_webview_window("main") { let _ = w.destroy(); }
                app.exit(0);
            });
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
