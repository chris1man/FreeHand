// The shell has no agent logic: it starts the bundled (or development) CLI's local server, talks to it the way
// the page does, and keeps it alive while the app is open. The server outlives the app: quitting or closing the
// window leaves running turns running, and ending the server is the server's own choice once idle.
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Server {
    pub url: String,
    pub stale: bool,
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

fn invalid_address() -> String {
    "The CLI returned an invalid local service address.".to_owned()
}

// Accepts only a local service address with its token: anything else is not something to show a page or send
// credentials to.
pub fn parse_address(line: &str) -> Result<Server, String> {
    let value: Value = serde_json::from_str(line).map_err(|_| invalid_address())?;
    let raw = value.get("url").and_then(|value| value.as_str()).ok_or_else(invalid_address)?;
    let url = url::Url::parse(raw).map_err(|_| invalid_address())?;
    let token = url.query_pairs().any(|(key, value)| key == "token" && !value.is_empty());
    if url.scheme() != "http" || url.host_str() != Some("127.0.0.1") || !token {
        return Err(invalid_address());
    }
    let stale = value.get("stale").and_then(|value| value.as_bool()) == Some(true);
    Ok(Server { url: url.as_str().to_owned(), stale })
}

pub fn origin_of(address: &str) -> String {
    url::Url::parse(address).map(|url| url.origin().ascii_serialization()).unwrap_or_default()
}

pub fn start_server(bin: &Path, cwd: &Path) -> Result<Server, String> {
    let mut command = Command::new(bin);
    command.args(["web", "--background"]).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The CLI is a console program, and Windows would otherwise open a console window for it.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let mut stdout = child.stdout.take().ok_or("The CLI did not report anything.")?;
    let mut stderr = child.stderr.take().ok_or("The CLI did not report anything.")?;
    let out = Arc::new(Mutex::new(String::new()));
    let err = Arc::new(Mutex::new(String::new()));
    let out_reader = {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stdout.read_to_string(&mut text);
            out.lock().unwrap().push_str(&text);
        })
    };
    let err_reader = {
        let err = err.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = stderr.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buffer[..read]);
                let mut kept = err.lock().unwrap();
                kept.push_str(&text);
                let count = kept.chars().count();
                if count > 4000 {
                    *kept = kept.chars().skip(count - 4000).collect();
                }
            }
        })
    };
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(45) {
                    let _ = child.kill();
                    return Err("Local service startup timed out (45 seconds).".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    let _ = out_reader.join();
    let _ = err_reader.join();
    let text = out.lock().unwrap().clone();
    let first = text.split('\n').next().unwrap_or("");
    if let Ok(server) = parse_address(first) {
        return Ok(server);
    }
    let message = err.lock().unwrap().trim().to_owned();
    if !message.is_empty() {
        return Err(message);
    }
    let status = status.map(|code| code.to_string()).unwrap_or_else(|| "null".into());
    Err(format!("freehand web --background exited with status {status}"))
}

pub fn call_service(address: &str, route: &str, body: Option<&Value>) -> Result<Value, String> {
    let base = url::Url::parse(address).map_err(|_| "The local service address is invalid.".to_owned())?;
    let token = base
        .query_pairs()
        .find(|(key, _)| key == "token")
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default();
    let target = format!("{}{}", base.origin().ascii_serialization(), route);
    let client = agent(Duration::from_secs(10));
    let authorization = format!("Bearer {token}");
    let mut response = match body {
        Some(value) => client
            .post(&target)
            .header("Authorization", &authorization)
            .header("Content-Type", "application/json")
            .send_json(value),
        None => client.get(&target).header("Authorization", &authorization).call(),
    }
    .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let data: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let message = data
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or("The local service refused this operation.");
        return Err(message.to_owned());
    }
    Ok(data)
}

// An app started from the Finder or a launcher does not get the shell's PATH, so the usual install locations are
// looked at too. FREEHAND_BIN names the command outright; a development run prefers the checkout's own CLI.
pub fn find_freehand(app: &tauri::AppHandle) -> Option<PathBuf> {
    if let Some(chosen) = std::env::var_os("FREEHAND_BIN") {
        if !chosen.is_empty() {
            return Some(PathBuf::from(chosen));
        }
    }
    let windows = cfg!(windows);
    let cli = if windows { "freehand.exe" } else { "freehand" };
    if cfg!(debug_assertions) {
        let local = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join(".venv")
            .join(if windows { "Scripts" } else { "bin" })
            .join(cli);
        if local.is_file() {
            return Some(local);
        }
    }
    if let Ok(dir) = tauri::Manager::path(app).resource_dir() {
        let bundled = dir.join("freehand").join(cli);
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    if let Some(chosen) = crate::state::read_state().get("cli").and_then(|value| value.as_str()) {
        let chosen = PathBuf::from(chosen);
        if chosen.is_file() {
            return Some(chosen);
        }
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
    }
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.into_iter().map(|dir| dir.join(cli)).find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_a_local_service_address_with_a_token() {
        let server = parse_address(r#"{"url":"http://127.0.0.1:8123/?token=t","stale":true}"#).unwrap();
        assert_eq!(server.url, "http://127.0.0.1:8123/?token=t");
        assert!(server.stale);
        assert!(!parse_address(r#"{"url":"http://127.0.0.1:8123/?token=t"}"#).unwrap().stale);
        for bad in [
            "not json",
            r#"{"url":"https://127.0.0.1:8123/?token=t"}"#,
            r#"{"url":"http://example.com/?token=t"}"#,
            r#"{"url":"http://127.0.0.1:8123/"}"#,
            r#"{"url":"http://127.0.0.1:8123/?token="}"#,
            r#"{}"#,
        ] {
            assert!(parse_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn origin_follows_the_address() {
        assert_eq!(origin_of("http://127.0.0.1:8123/?token=t#session/s1"), "http://127.0.0.1:8123");
        assert_eq!(origin_of("not a url"), "");
    }
}
