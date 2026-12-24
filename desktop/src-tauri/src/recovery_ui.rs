// The recovery page: when the local service cannot start, the shell says why and offers the ways out (retry,
// choose another CLI, open the data folder, installation help, quit), then waits for the person's choice.
use std::sync::mpsc::Sender;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "recovery";
const BRIDGE: &str = include_str!("../../ui/recovery-bridge.js");
const SCRIPTS: &str = "https://raw.githubusercontent.com/microsoft/FreeHand/main";

fn install_hint() -> String {
    if cfg!(target_os = "windows") {
        ".\\install.ps1 (in the Windows Beta source folder)".into()
    } else {
        format!("curl -LsSf {SCRIPTS}/install.sh | sh")
    }
}

fn script(error: &str) -> String {
    let quoted = |value: &str| serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into());
    BRIDGE
        .replace("__FREEHAND_DETAIL__", &quoted(error))
        .replace("__FREEHAND_INSTALL__", &quoted(&install_hint()))
}

fn open(app: &AppHandle, error: String, sender: Sender<String>) -> Result<(), String> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("recovery.html".into()))
        .title(format!("{} recovery", crate::package::PRODUCT_NAME))
        .inner_size(560.0, 420.0)
        .min_inner_size(420.0, 320.0)
        .center()
        .initialization_script(script(&error))
        .build()
        .map_err(|failure| failure.to_string())?;
    let _ = window.set_focus();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            let _ = sender.send("retry".into()); // closed without choosing: try again
        }
    });
    Ok(())
}

// Resolves to "retry", "cli", "data" or "quit".
pub async fn ask(app: &AppHandle, error: &str) -> String {
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    *app.state::<crate::Shell>().recovery.lock().unwrap() = Some(sender.clone());
    let outer = app.clone();
    let handle = app.clone();
    let detail = error.to_owned();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        crate::window::on_main(&outer, move || open(&handle, detail, sender))
    })
    .await
    .map_err(|failure| failure.to_string())
    .and_then(|result| result);
    if let Err(failure) = opened {
        eprintln!("The recovery page could not be opened: {failure}");
        return "quit".into();
    }
    let choice = tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(24 * 3600)))
        .await
        .ok()
        .and_then(|answer| answer.ok())
        .unwrap_or_else(|| "retry".into());
    let outer = app.clone();
    let handle = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        crate::window::on_main(&outer, move || {
            if let Some(window) = handle.get_webview_window(LABEL) {
                let _ = window.destroy();
            }
        })
    })
    .await;
    choice
}

// From the recovery page's buttons.
pub fn chosen(app: &AppHandle, choice: &str) {
    let sender = app.state::<crate::Shell>().recovery.lock().unwrap().clone();
    if let Some(sender) = sender {
        let _ = sender.send(choice.to_owned());
    }
}
