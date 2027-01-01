// Freehand's own notice for a reply that finished out of sight: a small card in the top right corner, in the app's
// look, that opens its session when clicked. macOS gives an app without an Apple team signature no notifications,
// and the system's grey banner is the system's look; this needs neither. It never takes focus from what the person
// is doing, and goes when they come back to the app.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const WIDTH: f64 = 384.0; // the card is 344 wide; the rest is room for its shadow
pub const HEIGHT: f64 = 320.0; // three cards, with room for their shadow
const GAP: f64 = 6.0; // from the work area's corner
const LABEL: &str = "notice";
const BRIDGE: &str = include_str!("../../ui/notice-bridge.js");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub title: String,
    pub body: String,
    pub id: String,
    pub ok: bool,
    pub dark: bool,
    pub lang: String,
    pub sound: bool,
}

// Cards shown before the notice page has finished loading wait here; a note that arrives earlier would be lost.
static LOADED: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Vec<Note>> = Mutex::new(Vec::new());

pub fn show(app: &AppHandle, note: Note) {
    if let Some(window) = app.get_webview_window(LABEL) {
        deliver(&window, note);
        return;
    }
    PENDING.lock().unwrap().push(note);
    // Created from a thread of its own through run_on_main_thread, like the main window: creating a WebView2
    // window from inside the event loop callback (the notify command runs on the main thread) left the second
    // webview's creation waiting forever for WebView2, which froze every later IPC call of the page.
    let handle = app.clone();
    std::thread::spawn(move || {
        let outer = handle.clone();
        let opened = crate::window::on_main(&outer, move || open(&handle));
        match opened {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("The notice window could not be opened: {error}"),
            Err(error) => eprintln!("The notice window could not be opened: {error}"),
        }
    });
}

fn deliver(window: &WebviewWindow, note: Note) {
    if LOADED.load(Ordering::SeqCst) {
        let _ = window.emit("notice", &note);
    } else {
        PENDING.lock().unwrap().push(note);
    }
}

fn loaded(app: &AppHandle) {
    LOADED.store(true, Ordering::SeqCst);
    let notes: Vec<Note> = PENDING.lock().unwrap().drain(..).collect();
    if let Some(window) = app.get_webview_window(LABEL) {
        for note in notes {
            let _ = window.emit("notice", &note);
        }
    }
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    LOADED.store(false, Ordering::SeqCst);
    // The window keeps one size and one place while it shows. Where no card is, the pointer passes through.
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("notice.html".into()))
        .title(format!("{} notice", crate::package::PRODUCT_NAME))
        .inner_size(WIDTH, HEIGHT)
        .visible(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible_on_all_workspaces(cfg!(target_os = "macos"))
        // A webview with browser arguments of its own needs a data directory of its own.
        .data_directory(crate::paths::user_data_dir().join("notice-webview"))
        .initialization_script(BRIDGE)
        .on_page_load(|window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                loaded(window.app_handle());
            }
        });
    #[cfg(target_os = "windows")]
    {
        builder = builder.additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --autoplay-policy=no-user-gesture-required",
        );
    }
    let window = builder.build()?;
    let _ = window.set_ignore_cursor_events(true);
    window.on_window_event(|event| {
        if let tauri::WindowEvent::Destroyed = event {
            LOADED.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

// Only while hidden: on the screen the person is using, at the work area's top right corner.
fn place(window: &WebviewWindow) {
    let cursor = window.cursor_position().ok();
    let monitor = cursor
        .and_then(|point| window.monitor_from_point(point.x, point.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let x = area.position.x as f64 + area.size.width as f64 - (WIDTH + GAP) * scale;
    let y = area.position.y as f64 + GAP * scale;
    let _ = window.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
    let _ = window.set_size(tauri::PhysicalSize::new(
        (WIDTH * scale).round() as u32,
        (HEIGHT * scale).round() as u32,
    ));
}

// From the notice page: whether it has cards; it says none only once it has painted itself empty.
pub fn resized(app: &AppHandle, has_cards: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = handle.get_webview_window(LABEL) else { return };
        if !has_cards {
            let _ = window.hide();
            return;
        }
        if window.is_visible().unwrap_or(false) {
            return;
        }
        place(&window);
        let _ = window.show();
    });
}

pub fn pointer(app: &AppHandle, over: bool) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_ignore_cursor_events(!over);
    }
}

pub fn clicked(app: &AppHandle, id: &str) {
    crate::window::focus_main(app);
    if !id.is_empty() {
        crate::window::tell(app, "session", Some(id.to_owned()));
    }
}

// The person is back in the app: they see it there.
pub fn clear(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        if LOADED.load(Ordering::SeqCst) {
            let _ = window.emit("clear", ());
        }
    }
}

// The app's window is gone. Left open, this window, which only ever hides, would keep the app running with
// nothing to see.
pub fn close(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    });
}
