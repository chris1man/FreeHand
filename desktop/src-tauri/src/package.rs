// The desktop package.json stays the place where the version and the update settings live (the same file the
// other three version strings must match). It is baked into the binary at build time.
use serde_json::Value;
use std::sync::OnceLock;

// The desktop product's name as Windows, macOS and Linux show it: the install folder, the shortcut, the
// application menu and its own state folder. It differs from the CLI and the page, which are still Freehand.
pub const PRODUCT_NAME: &str = "Freehandt";

fn manifest() -> &'static Value {
    static PACKAGE: OnceLock<Value> = OnceLock::new();
    PACKAGE.get_or_init(|| serde_json::from_str(include_str!("../../package.json")).unwrap_or(Value::Null))
}

pub fn version() -> String {
    manifest().get("version").and_then(|value| value.as_str()).unwrap_or(env!("CARGO_PKG_VERSION")).to_owned()
}

// A release build says which channel it is on; local and development builds read package.json.
pub fn update_channel() -> String {
    match option_env!("FREEHAND_UPDATE_CHANNEL") {
        Some(channel) if !channel.is_empty() => channel.to_owned(),
        _ => manifest().get("freehandUpdateChannel").and_then(|value| value.as_str()).unwrap_or("preview").to_owned(),
    }
}

pub fn platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

pub fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}
