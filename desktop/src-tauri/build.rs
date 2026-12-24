// The shell's own commands are reachable from the local service page (a remote origin to Tauri), so each one is
// named here to get an ACL permission; the capabilities then grant them to the window that needs them.
const COMMANDS: &[&str] = &[
    "pick_folder",
    "last_folder",
    "window_control",
    "get_shortcuts",
    "app_command",
    "remember_folder",
    "focus_window",
    "notify",
    "attention",
    "file_thumbnail",
    "save_as",
    "restart_service",
    "save_ui_state",
    "ack_ui_state",
    "check_updates",
    "set_shortcuts",
    "window_shortcut",
    "get_window_keys",
    "window_maximized",
    "drop_files",
    "notice_resize",
    "notice_open",
    "notice_pointer",
    "recovery_choice",
    "eval_result",
];

fn main() {
    // A fresh checkout has no bundled CLI yet (`npm run bundle:cli` writes it): the resource glob must resolve
    // for the crate to compile, and an empty folder simply bundles no CLI.
    let _ = std::fs::create_dir_all("../runtime/freehand");
    println!("cargo:rerun-if-changed=../package.json");
    println!("cargo:rerun-if-env-changed=FREEHAND_UPDATE_CHANNEL");
    println!("cargo:rerun-if-changed=../ui");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
