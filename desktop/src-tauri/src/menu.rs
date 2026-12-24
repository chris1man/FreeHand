// macOS keeps its native menu bar; every item sends the page the same command its own keys do. Windows and Linux
// have no native menu: the page's header carries the same commands instead.
use tauri::menu::{AboutMetadata, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::AppHandle;

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    let state = crate::state::read_state();
    let shortcuts = state.get("shortcuts").and_then(|value| value.as_object()).cloned().unwrap_or_default();
    let accel = |name: &str, fallback: &str| crate::shortcuts::menu_accelerator(&shortcuts, name, fallback);
    let settings = MenuItemBuilder::with_id("settings", "Settings…")
        .accelerator(accel("settings", "Mod+,")).build(app)?;
    let new_session = MenuItemBuilder::with_id("new", "New Session")
        .accelerator(accel("new", "Mod+N")).build(app)?;
    let open_folder = MenuItemBuilder::with_id("open-folder", "Open Folder…").accelerator("CmdOrCtrl+O")
        .build(app)?;
    let go_anywhere = MenuItemBuilder::with_id("find", "Go Anywhere…")
        .accelerator(accel("switcher", "Mod+K")).build(app)?;
    let find = MenuItemBuilder::with_id("findtext", "Find…").accelerator("CmdOrCtrl+F").build(app)?;
    let find_next = MenuItemBuilder::with_id("findnext", "Find Next").accelerator("CmdOrCtrl+G").build(app)?;
    let find_prev = MenuItemBuilder::with_id("findprev", "Find Previous").accelerator("CmdOrCtrl+Shift+G")
        .build(app)?;
    let files = MenuItemBuilder::with_id("workbench:files", "Files").accelerator(accel("files", "Alt+1"))
        .build(app)?;
    let git = MenuItemBuilder::with_id("workbench:git", "Git").accelerator(accel("git", "Alt+2")).build(app)?;
    let terminal = MenuItemBuilder::with_id("workbench:terminal", "Terminal")
        .accelerator(accel("terminal", "Alt+3")).build(app)?;
    let tasks = MenuItemBuilder::with_id("workbench:tasks", "Inbox").accelerator(accel("tasks", "Alt+4"))
        .build(app)?;
    let health = MenuItemBuilder::with_id("health", "Service Health").accelerator(accel("health", "Alt+5"))
        .build(app)?;
    let sidebar = MenuItemBuilder::with_id("sidebar", "Toggle Sidebar").accelerator(accel("sidebar", "Mod+B"))
        .build(app)?;
    let reload = MenuItemBuilder::with_id("reload", "Reload").accelerator("CmdOrCtrl+R").build(app)?;
    let devtools = MenuItemBuilder::with_id("devtools", "Toggle Developer Tools").accelerator("CmdOrCtrl+Alt+I")
        .build(app)?;
    let zoom_reset = MenuItemBuilder::with_id("zoom-reset", "Actual Size").accelerator("CmdOrCtrl+0").build(app)?;
    let zoom_in = MenuItemBuilder::with_id("zoom-in", "Zoom In").accelerator("CmdOrCtrl+=").build(app)?;
    let zoom_out = MenuItemBuilder::with_id("zoom-out", "Zoom Out").accelerator("CmdOrCtrl+-").build(app)?;
    let updates = MenuItemBuilder::with_id("check-updates", "Check for Updates…").build(app)?;

    let about = AboutMetadata {
        name: Some(crate::package::PRODUCT_NAME.into()),
        version: Some(crate::package::version()),
        ..Default::default()
    };
    let app_menu = SubmenuBuilder::new(app, crate::package::PRODUCT_NAME)
        .about(Some(about))
        .separator()
        .item(&settings)
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit_with_text(format!("Quit {}", crate::package::PRODUCT_NAME))
        .build()?;
    let file = SubmenuBuilder::new(app, "File")
        .item(&new_session)
        .item(&open_folder)
        .item(&go_anywhere)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .separator()
        .item(&find)
        .item(&find_next)
        .item(&find_prev)
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&files)
        .item(&git)
        .item(&terminal)
        .item(&tasks)
        .item(&health)
        .separator()
        .item(&sidebar)
        .separator()
        .item(&reload)
        .item(&devtools)
        .separator()
        .item(&zoom_reset)
        .item(&zoom_in)
        .item(&zoom_out)
        .separator()
        .fullscreen()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .bring_all_to_front()
        .build()?;
    let help = SubmenuBuilder::new(app, "Help").item(&health).item(&updates).build()?;
    let menu = MenuBuilder::new(app)
        .item(&app_menu)
        .item(&file)
        .item(&edit)
        .item(&view)
        .item(&window)
        .item(&help)
        .build()?;
    app.set_menu(menu)?;
    app.on_menu_event(move |app, event| handle(app, event.id().as_ref()));
    Ok(())
}

fn handle(app: &AppHandle, id: &str) {
    match id {
        "settings" => crate::window::tell(app, "settings", None),
        "new" => crate::window::tell(app, "new", None),
        "find" => crate::window::tell(app, "find", None),
        "findtext" => crate::window::tell(app, "findtext", None),
        "findnext" => crate::window::tell(app, "findnext", None),
        "findprev" => crate::window::tell(app, "findprev", None),
        "sidebar" => crate::window::tell(app, "sidebar", None),
        "health" => crate::window::tell(app, "workbench", Some("health".into())),
        "open-folder" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(folder) = crate::bridge::choose_folder(app.clone()).await {
                    crate::window::tell(&app, "folder", Some(folder));
                }
            });
        }
        "reload" => crate::window::reload(app),
        "devtools" => crate::window::toggle_devtools(app),
        "zoom-reset" => crate::window::zoom(app, 0),
        "zoom-in" => crate::window::zoom(app, 1),
        "zoom-out" => crate::window::zoom(app, -1),
        "check-updates" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let result = crate::updates::check_updates(app.clone()).await;
                let message = result.get("message").and_then(|value| value.as_str()).unwrap_or("");
                crate::window::message(&app, message);
            });
        }
        other => {
            if let Some(name) = other.strip_prefix("workbench:") {
                crate::window::tell(app, "workbench", Some(name.to_owned()));
            }
        }
    }
}
