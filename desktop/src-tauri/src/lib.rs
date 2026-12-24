// Freehand's desktop app: a window around `freehand web`.
//
// The shell has no agent logic. It asks the bundled (or development) CLI for the browser interface's server
// running in the background (`freehand web --background`, which starts one when there is none), and shows its
// page. The server outlives the app: quitting it, or closing its window, leaves running turns running, and
// opening it again shows them. The server ends by itself once idle. Sessions, settings and credentials are the
// terminal's, in ~/.freehand.
mod bridge;
mod menu;
mod notices;
mod package;
mod paths;
mod recovery;
mod recovery_ui;
mod service;
mod shortcuts;
mod state;
mod thumbnail;
mod updates;
mod view;
mod window;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;

pub struct Shell {
    pub address: Mutex<Option<String>>,         // the page's address, token included
    pub allowed_origin: Mutex<Option<String>>,  // updated whenever keep_server starts a server on a new port
    pub service_bin: Mutex<Option<PathBuf>>,
    pub service_stale: AtomicBool,
    pub unseen_turns: AtomicU64,
    pub normal_bounds: Mutex<Option<window::Bounds>>,
    pub maximized: AtomicBool,
    pub minimized: AtomicBool,
    pub zoom: Mutex<f64>,
    pub restarting: tauri::async_runtime::Mutex<()>,
    pub updates: tauri::async_runtime::Mutex<()>,
    pub recovery: Mutex<Option<std::sync::mpsc::Sender<String>>>,
    pub evals: Mutex<HashMap<u64, std::sync::mpsc::Sender<serde_json::Value>>>,
    pub smoke: bool,
}

impl Shell {
    fn new(smoke: bool) -> Self {
        Shell {
            address: Mutex::new(None),
            allowed_origin: Mutex::new(None),
            service_bin: Mutex::new(None),
            service_stale: AtomicBool::new(false),
            unseen_turns: AtomicU64::new(0),
            normal_bounds: Mutex::new(None),
            maximized: AtomicBool::new(false),
            minimized: AtomicBool::new(false),
            zoom: Mutex::new(1.0),
            restarting: tauri::async_runtime::Mutex::new(()),
            updates: tauri::async_runtime::Mutex::new(()),
            recovery: Mutex::new(None),
            evals: Mutex::new(HashMap::new()),
            smoke,
        }
    }
}

pub fn run() {
    let smoke = std::env::var("FREEHAND_DESKTOP_SMOKE").map(|value| value == "1").unwrap_or(false);
    if smoke {
        // A check of a build is an app of its own: a temp profile, never the open app's state or home.
        let profile = window::smoke::profile();
        std::env::set_var("FREEHAND_DESKTOP_USER_DATA", &profile);
        std::env::set_var("FREEHAND_HOME", profile.join("home"));
    }
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Shell::new(smoke))
        .invoke_handler(tauri::generate_handler![
            bridge::pick_folder,
            bridge::last_folder,
            bridge::window_control,
            bridge::get_shortcuts,
            bridge::app_command,
            bridge::remember_folder,
            bridge::focus_window,
            bridge::notify,
            bridge::attention,
            bridge::file_thumbnail,
            bridge::save_as,
            bridge::restart_service,
            bridge::save_ui_state,
            bridge::ack_ui_state,
            bridge::check_updates,
            bridge::set_shortcuts,
            bridge::window_shortcut,
            bridge::get_window_keys,
            bridge::window_maximized,
            bridge::drop_files,
            bridge::notice_resize,
            bridge::notice_open,
            bridge::notice_pointer,
            bridge::recovery_choice,
            bridge::eval_result,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            menu::install(&handle)?;
            tauri::async_runtime::spawn(async move { window::launch(handle).await });
            Ok(())
        });
    if !smoke {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::focus_main(app);
        }));
    }
    builder.run(tauri::generate_context!()).expect("error while running the desktop shell");
}
