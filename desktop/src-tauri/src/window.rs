// The shell's window: it shows the local service's page and nothing else, remembers where it was, reports being
// maximized, clears the notice and the taskbar hand when the person is back, and saves drafts before the service
// is replaced. Closing the window ends the app; the server and its running turns carry on.
use serde_json::{json, Map, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

use crate::service::{self, Server};
use crate::{state, view, Shell};

const BRIDGE: &str = include_str!("../../ui/bridge.js");

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

pub fn focus_main(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        if window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn tell(app: &AppHandle, name: &str, value: Option<String>) {
    if let Some(window) = main_window(app) {
        let _ = window.emit("command", json!({ "name": name, "value": value }));
    }
}

pub fn reload(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.reload();
    }
}

pub fn toggle_devtools(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        if window.is_devtools_open() {
            window.close_devtools();
        } else {
            window.open_devtools();
        }
    }
}

pub fn zoom(app: &AppHandle, direction: i32) {
    let Some(window) = main_window(app) else { return };
    let shell = app.state::<Shell>();
    let mut level = shell.zoom.lock().unwrap();
    *level = match direction {
        0 => 1.0,
        1 => (*level * 1.2).min(3.0),
        _ => (*level / 1.2).max(0.5),
    };
    let _ = window.set_zoom(*level);
}

pub fn message(app: &AppHandle, text: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let dialog = app.dialog().message(text).title(crate::package::PRODUCT_NAME).kind(MessageDialogKind::Info);
    let dialog = match main_window(app) { Some(window) => dialog.parent(&window), None => dialog };
    let _ = dialog.blocking_show();
}

// A question whose answer is a choice: the dialog is owned by the main window so it opens in front of it.
pub fn choice(app: &AppHandle, text: &str, primary: &str, secondary: &str) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let dialog = app
        .dialog()
        .message(text)
        .title(crate::package::PRODUCT_NAME)
        .kind(MessageDialogKind::Info)
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(primary.into(), secondary.into()));
    let dialog = match main_window(app) { Some(window) => dialog.parent(&window), None => dialog };
    dialog.blocking_show()
}

// Tauri wants windows created on the main thread; the launch, recovery and command paths run elsewhere.
pub fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(f());
    })
    .map_err(|error| error.to_string())?;
    receiver.recv().map_err(|error| error.to_string())
}

fn script() -> String {
    BRIDGE
        .replace("__FREEHAND_PLATFORM__", crate::package::platform())
        .replace("__FREEHAND_PRODUCT__", crate::package::PRODUCT_NAME)
}

fn create_main(app: &AppHandle, address: &str) -> Result<WebviewWindow, String> {
    let shell = app.state::<Shell>();
    let origin = service::origin_of(address);
    *shell.allowed_origin.lock().unwrap() = Some(origin.clone());
    let saved = state::read_state();
    let bounds = saved.get("bounds").and_then(|value| serde_json::from_value::<Bounds>(value.clone()).ok());
    let session = saved.get("session").and_then(|value| value.as_str()).unwrap_or("").to_owned();
    let url = url::Url::parse(&format!("{address}{session}")).map_err(|error| error.to_string())?;

    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
        .title(crate::package::PRODUCT_NAME)
        .inner_size(bounds.map(|b| b.width as f64).unwrap_or(1280.0), bounds.map(|b| b.height as f64).unwrap_or(860.0))
        .min_inner_size(420.0, 480.0)
        .visible(false)
        .initialization_script(script())
        .on_page_load(|window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                loaded(window.app_handle(), &window);
            }
        });
    if let Some(bounds) = bounds {
        builder = builder.position(bounds.x as f64, bounds.y as f64);
    }
    let navigation_app = app.clone();
    let new_window_app = app.clone();
    builder = builder
        .on_navigation(move |target| {
            if service::origin_of(target.as_str()) == origin {
                return true;
            }
            if target.scheme() == "http" || target.scheme() == "https" {
                let _ = navigation_app.opener().open_url(target.as_str(), None::<&str>);
            }
            false
        })
        .on_new_window(move |target, _features| {
            if target.scheme() == "http" || target.scheme() == "https" {
                let _ = new_window_app.opener().open_url(target.as_str(), None::<&str>);
            }
            tauri::webview::NewWindowResponse::Deny
        });
    #[cfg(target_os = "macos")]
    // on macOS the native buttons sit in the sidebar; on Windows and Linux the page draws the whole top edge
    {
        builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.decorations(false);
    }
    let window = builder.build().map_err(|error| error.to_string())?;
    let handle = app.clone();
    let event_window = window.clone();
    window.on_window_event(move |event| on_window_event(&handle, &event_window, event));
    if !shell.smoke {
        // a page that failed to load, or never drew, still gets its window
        let fallback = window.clone();
        let smoke = shell.smoke;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            if !smoke && !fallback.is_visible().unwrap_or(true) {
                let _ = fallback.show();
            }
        });
    }
    Ok(window)
}

// A minimized window is still a visible page in WebView2: the compositor keeps its 60 Hz frames and the sidebar
// ring keeps animating. Hiding the webview itself makes the page hidden (document.hidden), as in Electron; the
// freehand-window-visibility event tells the page the same thing for the moments the two disagree.
fn sync_minimized(app: &AppHandle, window: &WebviewWindow) {
    let minimized = window.is_minimized().unwrap_or(false);
    let shell = app.state::<Shell>();
    if shell.minimized.swap(minimized, Ordering::SeqCst) != minimized {
        let script = format!(
            "window.dispatchEvent(new CustomEvent('freehand-window-visibility', {{ detail: {} }}));",
            !minimized
        );
        let webview = app.get_webview("main");
        if minimized {
            view::eval_fire(window, &script);
            if let Some(webview) = webview {
                let _ = webview.hide();
            }
        } else {
            if let Some(webview) = webview {
                let _ = webview.show();
            }
            view::eval_fire(window, &script);
        }
    }
}

fn report_maximized(app: &AppHandle, window: &WebviewWindow) {
    let maximized = window.is_maximized().unwrap_or(false);
    app.state::<Shell>().maximized.store(maximized, Ordering::SeqCst);
    let _ = window.emit("window-maximized", maximized);
}

fn loaded(app: &AppHandle, window: &WebviewWindow) {
    let shell = app.state::<Shell>();
    if !shell.smoke {
        let _ = window.show();
    }
    report_maximized(app, window);
    shell.minimized.store(false, Ordering::SeqCst);         // a freshly loaded page starts shown
    sync_minimized(app, window);
    if shell.service_stale.load(Ordering::SeqCst) {
        show_service_update(app);
    }
    if shell.smoke {
        smoke::run(app.clone(), window.clone());
    }
}

fn on_window_event(app: &AppHandle, window: &WebviewWindow, event: &tauri::WindowEvent) {
    let shell = app.state::<Shell>();
    sync_minimized(app, window);
    match event {
        tauri::WindowEvent::CloseRequested { .. } => {
            if !shell.smoke && !window.is_fullscreen().unwrap_or(false) {
                if let Some(bounds) = *shell.normal_bounds.lock().unwrap() {
                    let mut change = Map::new();
                    change.insert("bounds".into(), serde_json::to_value(bounds).unwrap_or(Value::Null));
                    state::remember(change);
                }
            }
        }
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
            let maximized = window.is_maximized().unwrap_or(false);
            let fullscreen = window.is_fullscreen().unwrap_or(false);
            let minimized = window.is_minimized().unwrap_or(false);
            if !maximized && !fullscreen && !minimized {
                if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
                    *shell.normal_bounds.lock().unwrap() = Some(Bounds {
                        x: position.x,
                        y: position.y,
                        width: size.width,
                        height: size.height,
                    });
                }
            }
            if maximized != shell.maximized.load(Ordering::SeqCst) {
                shell.maximized.store(maximized, Ordering::SeqCst);
                let _ = window.emit("window-maximized", maximized);
            }
        }
        tauri::WindowEvent::Focused(true) => {
            crate::notices::clear(app);
            shell.unseen_turns.store(0, Ordering::SeqCst);
            let _ = window.request_user_attention(None);
            #[cfg(target_os = "macos")]
            {
                let _ = window.set_badge_count(None);
            }
        }
        tauri::WindowEvent::Destroyed => {
            crate::notices::close(app);
            app.exit(0);
        }
        _ => {}
    }
}

fn replay_recovery(address: &str) -> Result<(), String> {
    let path = crate::paths::recovery_path();
    let changes = crate::recovery::read(&path);
    if !changes.is_empty() {
        service::call_service(address, "/api/workbench/state", Some(&json!({ "changes": changes })))?;
        crate::recovery::ack(&path, &changes)?;
    }
    Ok(())
}

const UPDATED_NOTICE_ZH: &str = "应用已更新，本地服务将在当前任务结束后自动切换到新版。";
const UPDATED_NOTICE_EN: &str =
    "The app was updated. The local service will switch to the new version when running tasks finish.";

fn show_service_update(app: &AppHandle) {
    let shell = app.state::<Shell>();
    if !shell.service_stale.load(Ordering::SeqCst) {
        return;
    }
    if let Some(window) = main_window(app) {
        let script = format!(
            "notice(document.documentElement.lang === 'zh-CN' ? '{UPDATED_NOTICE_ZH}' : '{UPDATED_NOTICE_EN}');"
        );
        view::eval_fire(&window, &script);
    }
}

enum Ping {
    Busy(Option<bool>),
    Failed,
}

fn ping(url: &str, token: &str) -> Ping {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = match agent.get(url).header("Authorization", &format!("Bearer {token}")).call() {
        Ok(response) => response,
        Err(_) => return Ping::Failed,
    };
    if !(200..300).contains(&response.status().as_u16()) {
        return Ping::Failed;
    }
    let busy = response
        .body_mut()
        .read_json::<Value>()
        .ok()
        .and_then(|data| data.get("busy").and_then(|value| value.as_bool()));
    Ping::Busy(busy)
}

// While the app is open it keeps the server alive and recovers it if it stops answering. A busy older build is
// replaced once idle; ensure() checks again before stopping it, since another window may have started a task.
fn keep_server(app: AppHandle, bin: std::path::PathBuf) {
    std::thread::spawn(move || {
        let mut misses = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(60));
            if main_window(&app).is_none() {
                return;
            }
            tauri::async_runtime::block_on(async {
                let shell = app.state::<Shell>();
                let Some(address) = shell.address.lock().unwrap().clone() else { return };
                let Ok(base) = url::Url::parse(&address) else { return };
                let token = base
                    .query_pairs()
                    .find(|(key, _)| key == "token")
                    .map(|(_, value)| value.into_owned())
                    .unwrap_or_default();
                let url = format!("{}/api/ping", base.origin().ascii_serialization());
                let reply = tauri::async_runtime::spawn_blocking(move || ping(&url, &token))
                    .await
                    .unwrap_or(Ping::Failed);
                let mut replace = false;
                match reply {
                    Ping::Busy(busy) => {
                        misses = 0;
                        if shell.service_stale.load(Ordering::SeqCst) && busy == Some(false) {
                            replace = true;
                        }
                    }
                    Ping::Failed => misses += 1,
                }
                if replace || misses >= 2 {
                    misses = 0;
                    let _ = restart_service(app.clone(), false).await; // tried again in a minute
                }
            });
        }
    });
    let _ = bin;
}

async fn start_and_show(app: &AppHandle, bin: &std::path::Path) -> Result<(), String> {
    let cwd = std::path::PathBuf::from(state::last_folder());
    let launched = bin.to_owned();
    let server: Server = tauri::async_runtime::spawn_blocking(move || service::start_server(&launched, &cwd))
        .await
        .map_err(|error| error.to_string())??;
    let shell = app.state::<Shell>();
    *shell.address.lock().unwrap() = Some(server.url.clone());
    shell.service_stale.store(server.stale, Ordering::SeqCst);
    *shell.service_bin.lock().unwrap() = Some(bin.to_owned());
    let recovery_address = server.url.clone();
    tauri::async_runtime::spawn_blocking(move || replay_recovery(&recovery_address))
        .await
        .map_err(|error| error.to_string())??;
    let outer = app.clone();
    let handle = app.clone();
    let target = server.url.clone();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        on_main(&outer, move || create_main(&handle, &target))
    })
    .await
    .map_err(|error| error.to_string())??;
    drop(opened);
    keep_server(app.clone(), bin.to_owned());
    if !crate::updates::development() && !shell.smoke {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(15));
            let _ = tauri::async_runtime::block_on(crate::updates::check_updates(handle));
        });
    }
    Ok(())
}

async fn choose_cli(app: &AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let handle = app.clone();
    let parent = main_window(app);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = parent.as_ref().map_or_else(|| handle.dialog().file(), |window| {
            handle.dialog().file().set_parent(window)
        });
        dialog.set_title("Choose the freehand executable").blocking_pick_file()
    })
    .await
    .ok()
    .flatten();
    picked
        .and_then(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
}

pub async fn launch(app: AppHandle) {
    let smoke = app.state::<Shell>().smoke;
    loop {
        let error: String;
        if let Some(bin) = service::find_freehand(&app) {
            match start_and_show(&app, &bin).await {
                Ok(()) => return,
                Err(failure) => error = failure,
            }
        } else {
            error = format!(
                "The bundled CLI is missing. Reinstall {}, or choose an existing CLI for development.",
                crate::package::PRODUCT_NAME
            );
        }
        if smoke {
            eprintln!("{error}");
            app.exit(1);
            return;
        }
        match crate::recovery_ui::ask(&app, &error).await.as_str() {
            "quit" => {
                app.exit(0);
                return;
            }
            "cli" => {
                if let Some(chosen) = choose_cli(&app).await {
                    let mut change = Map::new();
                    change.insert("cli".into(), Value::String(chosen));
                    state::remember(change);
                }
            }
            "data" => {
                let home = crate::paths::home_dir().to_string_lossy().into_owned();
                let _ = app.opener().open_path(home, None::<&str>);
            }
            _ => {}
        }
    }
}

pub async fn restart_service(app: AppHandle, stop: bool) -> Result<(), String> {
    let shell = app.state::<Shell>();
    let _ = &shell.restarting;
    let _guard = shell.restarting.lock().await;
    let hash = match main_window(&app).and_then(|window| window.url().ok()) {
        Some(url) => url.fragment().map(|fragment| format!("#{fragment}")).unwrap_or_default(),
        None => state::read_state().get("session").and_then(|value| value.as_str()).unwrap_or("").to_owned(),
    };
    if let Some(window) = main_window(&app) {
        let _ = view::eval_json(
            &app,
            &window,
            "keepDraft(); saveDrafts(); document.body.inert = true; notice('Reconnecting to the local service…'); \
             return window.freehandStorage?.flush();",
        )
        .await;
    }
    let current = shell.address.lock().unwrap().clone();
    if stop {
        if let Some(address) = current {
            let _ = tauri::async_runtime::spawn_blocking(move || {
                service::call_service(&address, "/api/shutdown", Some(&json!({})))
            })
            .await;
            tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(750))).await.ok();
        }
    }
    let bin = shell
        .service_bin
        .lock()
        .unwrap()
        .clone()
        .or_else(|| service::find_freehand(&app))
        .ok_or_else(|| "The bundled CLI is missing.".to_owned())?;
    let cwd = std::path::PathBuf::from(state::last_folder());
    let server: Server = {
        let bin = bin.clone();
        tauri::async_runtime::spawn_blocking(move || service::start_server(&bin, &cwd))
            .await
            .map_err(|error| error.to_string())??
    };
    shell.service_stale.store(server.stale, Ordering::SeqCst);
    let previous = shell.address.lock().unwrap().clone();
    if server.stale && previous.as_deref() == Some(server.url.as_str()) {
        // it became busy again: leave its page and stream in place
        show_service_update(&app);
        if let Some(window) = main_window(&app) {
            view::eval_fire(&window, "document.body.inert = false");
        }
        return Ok(());
    }
    *shell.address.lock().unwrap() = Some(server.url.clone());
    *shell.allowed_origin.lock().unwrap() = Some(service::origin_of(&server.url));
    let recovery_address = server.url.clone();
    tauri::async_runtime::spawn_blocking(move || replay_recovery(&recovery_address))
        .await
        .map_err(|error| error.to_string())??;
    if let Some(window) = main_window(&app) {
        let target = format!("{}{}", server.url, hash);
        let handle = app.clone();
        let url = url::Url::parse(&target).map_err(|error| error.to_string())?;
        let navigated = tauri::async_runtime::spawn_blocking(move || on_main(&handle, move || window.navigate(url)))
            .await
            .map_err(|error| error.to_string())??;
        navigated.map_err(|error| error.to_string())?;
    }
    if let Some(window) = main_window(&app) {
        view::eval_fire(&window, "document.body.inert = false");
    }
    Ok(())
}

// Checking a build is an app of its own: load the page, report what it shows, release the service and quit. The
// profile is a temp folder, so the open app's state and lock are never touched.
pub mod smoke {
    use super::*;

    pub fn profile() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("freehand-smoke-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub fn run(app: AppHandle, window: WebviewWindow) {
        tauri::async_runtime::spawn(async move { finish(app, window).await });
    }

    async fn finish(app: AppHandle, window: WebviewWindow) {
        let wait = "return await new Promise(resolve => { const started = Date.now(); const check = () => \
            typeof view !== 'undefined' && view.overview || Date.now() - started > 10000 ? resolve() : \
            setTimeout(check, 100); check(); });";
        let _ = view::eval_json(&app, &window, wait).await;
        let report = "return ({title: document.title, page: Boolean(document.getElementById('app')), \
            bridge: typeof window.freehandDesktop?.pickFolder, about: document.getElementById('about')?.textContent, \
            headerButtons: document.querySelectorAll('.head-tools > button').length, \
            appMenu: Boolean(document.getElementById('app-menu')), \
            workspaceOverview: Boolean(document.querySelector('.workspace-menu.icon')), \
            ready: typeof view !== 'undefined' && Boolean(view.overview), \
            signedIn: !location.search.includes('token=')});";
        let mut report = view::eval_json(&app, &window, report).await.unwrap_or(Value::Null);
        if !cfg!(target_os = "macos") {
            let _ = view::eval_json(
                &app,
                &window,
                "window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, \
                 cancelable: true }));",
            )
            .await;
            let opened = view::eval_json(
                &app,
                &window,
                "return await new Promise(resolve => setTimeout(() => \
                 resolve(Boolean(document.querySelector('dialog.palette[open]'))), 400));",
            )
            .await
            .unwrap_or(Value::Null);
            if let Some(object) = report.as_object_mut() {
                object.insert("accelerator".into(), opened);
            }
        }
        println!("{}", serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
        let field = |name: &str| report.get(name).cloned().unwrap_or(Value::Null);
        let passed = field("page").as_bool() == Some(true)
            && field("ready").as_bool() == Some(true)
            && field("bridge").as_str() == Some("function")
            && field("appMenu").as_bool() == Some(true)
            && (cfg!(target_os = "macos") || field("accelerator").as_bool() == Some(true));
        let address = app.state::<Shell>().address.lock().unwrap().clone();
        let stopped = match address {
            Some(address) => tauri::async_runtime::spawn_blocking(move || {
                service::call_service(&address, "/api/shutdown", Some(&json!({})))
            })
            .await
            .map(|result| result.is_ok())
            .unwrap_or(false),
            None => false,
        };
        app.exit(if passed && stopped { 0 } else { 1 });
    }
}
