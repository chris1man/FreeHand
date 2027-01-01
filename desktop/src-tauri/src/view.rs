// Evaluating scripts in the page and waiting for their result, the way Electron's executeJavaScript did. The
// script reports its result through the `eval_result` command: WebView2's own script-result callback answers every
// script with an empty object, and IPC works the same on every platform.
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::Shell;

pub async fn eval_json(app: &AppHandle, window: &tauri::WebviewWindow, script: &str) -> Result<Value, String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let (sender, receiver) = std::sync::mpsc::channel::<Value>();
    app.state::<Shell>().evals.lock().unwrap().insert(id, sender);
    let body = format!(
        "(() => {{ const done = (ok, value) => window.__TAURI__.core.invoke('eval_result', {{ id: {id}, ok, \
         value: value === undefined ? null : value, error: ok ? '' : String(value && value.stack || value) }}) \
         .catch(() => {{}}); Promise.resolve().then(() => (async () => {{ {script} }})()) \
         .then((value) => done(true, value), (error) => done(false, error)); }})()"
    );
    let result = window.eval(body).map_err(|error| error.to_string());
    if result.is_ok() {
        let answer = tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(15)))
            .await
            .map_err(|error| error.to_string())?;
        app.state::<Shell>().evals.lock().unwrap().remove(&id);
        return answer.map_err(|_| "The page did not answer.".to_owned());
    }
    app.state::<Shell>().evals.lock().unwrap().remove(&id);
    result.map(|_| Value::Null)
}

// A script whose result nobody waits for.
pub fn eval_fire(window: &tauri::WebviewWindow, script: &str) {
    let _ = window.eval(format!("(() => {{ {script} }})()"));
}
