// The commands the page's bridge (ui/bridge.js) calls. The page is the local service's own page: Tauri only lets
// http://127.0.0.1 pages reach these (capabilities/main.json), and each window only its own notice or recovery
// commands. Everything else the page does goes through the same local API the browser uses.
use base64::Engine;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::shortcuts::{self, Action};
use crate::{state, Shell};

const DROP_LIMIT: u64 = 21_000_000; // above the 20 MB image limit; larger files only report their size

pub async fn choose_folder(app: AppHandle) -> Option<String> {
    let handle = app.clone();
    // The dialog belongs to the main window: without a parent Windows may open it behind the window, where it is
    // not seen at all.
    let parent = crate::window::main_window(&app);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = parent.as_ref().map_or_else(|| handle.dialog().file(), |window| {
            handle.dialog().file().set_parent(window)
        });
        dialog.blocking_pick_folder()
    })
    .await
    .ok()
    .flatten();
    let folder = picked
        .and_then(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())?;
    state::remember_folder(Some(folder.clone()));
    Some(folder)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    Ok(choose_folder(app).await)
}

#[tauri::command]
pub fn last_folder() -> Option<String> {
    state::selected_folder()
}

#[tauri::command]
pub fn window_control(app: AppHandle, action: String) -> Result<(), String> {
    let Some(window) = crate::window::main_window(&app) else { return Ok(()) };
    match action.as_str() {
        "minimize" => window.minimize(),
        "maximize" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "close" => window.close(),
        _ => Ok(()),
    }
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_shortcuts() -> Value {
    state::read_state()
        .get("shortcuts")
        .cloned()
        .filter(|value| value.is_object())
        .unwrap_or_else(|| json!({}))
}

#[tauri::command]
pub fn app_command(app: AppHandle, name: String) {
    match name.as_str() {
        "quit" => app.exit(0),
        "reload" => crate::window::reload(&app),
        "devtools" => crate::window::toggle_devtools(&app),
        _ => {}
    }
}

#[tauri::command]
pub fn remember_folder(folder: Option<String>) {
    state::remember_folder(folder);
}

#[tauri::command]
pub fn focus_window(app: AppHandle) {
    crate::window::focus_main(&app);
}

#[tauri::command]
pub fn notify(app: AppHandle, title: String, body: String, id: String, look: Value) {
    // The person is looking at the app: the page shows the reply itself.
    if crate::window::main_window(&app).map(|window| window.is_focused().unwrap_or(false)).unwrap_or(false) {
        return;
    }
    let clip = |text: &str, limit: usize| text.chars().take(limit).collect::<String>();
    let ok = look.get("ok").and_then(|value| value.as_bool()).unwrap_or(false);
    let dark = look.get("dark").and_then(|value| value.as_bool()).unwrap_or(false);
    let lang = clip(look.get("lang").and_then(|value| value.as_str()).unwrap_or("en"), 16);
    let title = if title.is_empty() { crate::package::PRODUCT_NAME.to_owned() } else { clip(&title, 200) };
    crate::notices::show(
        &app,
        crate::notices::Note { title, body: clip(&body, 500), id, ok, dark, lang, sound: true },
    );
}

#[tauri::command]
pub fn attention(app: AppHandle) {
    let Some(window) = crate::window::main_window(&app) else { return };
    if window.is_focused().unwrap_or(false) {
        return;
    }
    let count = app.state::<Shell>().unseen_turns.fetch_add(1, Ordering::SeqCst) + 1;
    #[cfg(target_os = "macos")]
    {
        let _ = window.set_badge_count(Some(count as i64));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = count;
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}

#[tauri::command]
pub async fn file_thumbnail(path: String) -> String {
    tauri::async_runtime::spawn_blocking(move || crate::thumbnail::thumbnail(&path)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn save_as(app: AppHandle, name: String) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let base = if base.is_empty() { "artifact".to_owned() } else { base.to_owned() };
    let handle = app.clone();
    let parent = crate::window::main_window(&app);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let dialog = parent.as_ref().map_or_else(|| handle.dialog().file(), |window| {
            handle.dialog().file().set_parent(window)
        });
        dialog.set_file_name(base).blocking_save_file()
    })
    .await
    .ok()
    .flatten();
    picked
        .and_then(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn restart_service(app: AppHandle) -> Result<Value, String> {
    crate::window::restart_service(app, true).await?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn save_ui_state(changes: Value) -> Result<(), String> {
    let changes = changes.as_object().ok_or("Invalid UI preference key")?;
    crate::recovery::save(&crate::paths::recovery_path(), changes)
}

#[tauri::command]
pub fn ack_ui_state(changes: Value) -> Result<(), String> {
    let changes = changes.as_object().ok_or("Invalid UI preference key")?;
    crate::recovery::ack(&crate::paths::recovery_path(), changes)
}

#[tauri::command]
pub async fn check_updates(app: AppHandle) -> Value {
    crate::updates::check_updates(app).await
}

fn shortcuts_from_state() -> Map<String, Value> {
    state::read_state().get("shortcuts").and_then(|value| value.as_object()).cloned().unwrap_or_default()
}

fn window_keys() -> Vec<(String, String)> {
    shortcuts::window_actions(&shortcuts_from_state())
        .into_iter()
        .map(|(combo, action)| (combo, action.label()))
        .collect()
}

#[tauri::command]
pub fn get_window_keys() -> Vec<(String, String)> {
    window_keys()
}

#[tauri::command]
pub fn set_shortcuts(app: AppHandle, keys: Map<String, Value>) -> Result<(), String> {
    shortcuts::validate(&keys)?;
    let mut change = Map::new();
    change.insert("shortcuts".into(), Value::Object(keys));
    state::remember(change);
    crate::menu::install(&app).map_err(|error| error.to_string())?;
    if let Some(window) = crate::window::main_window(&app) {
        let _ = window.emit("window-keys", window_keys());
    }
    Ok(())
}

#[tauri::command]
pub fn window_shortcut(app: AppHandle, pressed: String) {
    let Some(action) = shortcuts::window_actions(&shortcuts_from_state())
        .into_iter()
        .find(|(combo, _)| combo == &pressed)
        .map(|(_, action)| action)
    else {
        return;
    };
    match action {
        Action::Tell(name) => crate::window::tell(&app, name, None),
        Action::Workbench(name) => crate::window::tell(&app, "workbench", Some(name.to_owned())),
        Action::OpenFolder => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(folder) = choose_folder(app.clone()).await {
                    crate::window::tell(&app, "folder", Some(folder));
                }
            });
        }
        Action::DevTools => crate::window::toggle_devtools(&app),
    }
}

#[tauri::command]
pub fn window_maximized(app: AppHandle) -> bool {
    crate::window::main_window(&app).and_then(|window| window.is_maximized().ok()).unwrap_or(false)
}

fn content_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" | "markdown" | "csv" | "tsv" | "json" | "js" | "mjs" | "cjs" | "ts" | "tsx"
        | "jsx" | "css" | "html" | "htm" | "xml" | "yaml" | "yml" | "toml" | "py" | "rs" | "go" | "java"
        | "c" | "h" | "cpp" | "hpp" | "sh" | "bat" | "ps1" | "sql" | "ini" | "cfg" | "conf" | "env" => {
            "text/plain"
        }
        _ => "",
    }
}

// A dropped file: its path on disk, its name, size and type, and its bytes while they are small enough to be read
// for an image preview or a text attachment. Larger files report only their size.
fn dropped_file(path: &str) -> Option<Value> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let candidate = Path::new(path);
    let name = candidate.file_name()?.to_string_lossy().into_owned();
    let metadata = std::fs::metadata(candidate).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let size = metadata.len();
    let data = if size <= DROP_LIMIT {
        std::fs::read(candidate).ok().map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
    } else {
        None
    };
    Some(json!({ "path": path, "name": name, "size": size, "type": content_type(candidate), "data": data }))
}

#[cfg(target_os = "windows")]
fn shift_pressed() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 }
}

#[cfg(not(target_os = "windows"))]
fn shift_pressed() -> bool {
    false
}

#[tauri::command]
pub async fn drop_files(paths: Vec<String>) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        let files: Vec<Value> = paths.iter().filter_map(|path| dropped_file(path)).collect();
        json!({ "shift": shift_pressed(), "files": files })
    })
    .await
    .unwrap_or_else(|_| json!({ "shift": false, "files": [] }))
}

#[tauri::command]
pub fn notice_resize(app: AppHandle, window: WebviewWindow, height: f64) {
    if window.label() != "notice" {
        return;
    }
    crate::notices::resized(&app, height != 0.0);
}

#[tauri::command]
pub fn notice_open(app: AppHandle, window: WebviewWindow, id: String) {
    if window.label() != "notice" {
        return;
    }
    crate::notices::clicked(&app, &id);
}

#[tauri::command]
pub fn notice_pointer(window: WebviewWindow, over: bool) {
    if window.label() != "notice" {
        return;
    }
    crate::notices::pointer(window.app_handle(), over);
}

#[tauri::command]
pub fn recovery_choice(app: AppHandle, window: WebviewWindow, choice: String) {
    if window.label() != "recovery" {
        return;
    }
    crate::recovery_ui::chosen(&app, &choice);
}

// The page-side half of view::eval_json: a script reports its settled value here.
#[tauri::command]
pub fn eval_result(app: AppHandle, id: u64, ok: bool, value: Option<Value>, error: Option<String>) {
    let sender = app.state::<Shell>().evals.lock().unwrap().remove(&id);
    if let Some(sender) = sender {
        let answer = if ok { value.unwrap_or(Value::Null) } else { Value::String(error.unwrap_or_default()) };
        let _ = sender.send(answer);
    }
}
