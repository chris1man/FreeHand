// Release discovery is separate from installation: preview releases need not have a prerelease SemVer suffix.
// The Tauri shell has no electron-updater behind it, so every platform offers the official installer for this
// computer and the person replaces the app with it (the same path Windows always took).
use semver::Version;
use serde_json::{json, Value};
use std::time::Duration;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

pub const RELEASES: &str = "https://github.com/microsoft/FreeHand/releases";
pub const API: &str = "https://api.github.com/repos/microsoft/FreeHand/releases";
const FAILED: &str = "Update check failed. Check your connection and try again; no update was installed.";

pub struct Target {
    pub platform: &'static str,
    pub arch: &'static str,
    pub package_type: String,
}

impl Target {
    pub fn current(package_type: String) -> Self {
        Target { platform: crate::package::platform(), arch: crate::package::arch(), package_type }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Manual { url: Option<String>, reason: &'static str },
    Unavailable(String),
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

pub fn published_releases(channel: &str) -> Result<Vec<Value>, String> {
    if !["preview", "stable"].contains(&channel) {
        return Err("Invalid update channel".into());
    }
    let url = if channel == "stable" { format!("{API}/latest") } else { format!("{API}?per_page=100") };
    let mut response = agent(Duration::from_secs(20))
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Freehand-desktop")
        .call()
        .map_err(|_| "Release discovery failed".to_string())?;
    let status = response.status().as_u16();
    if status == 404 && channel == "stable" {
        return Ok(Vec::new());
    }
    if !(200..300).contains(&status) {
        return Err("Release discovery failed".into());
    }
    let data: Value = response.body_mut().read_json().map_err(|_| "Invalid release response".to_string())?;
    if channel == "stable" {
        return Ok(vec![data]);
    }
    data.as_array().cloned().ok_or_else(|| "Invalid release response".to_string())
}

fn valid_version(value: &str) -> Option<Version> {
    // node-semver's valid() accepts a leading v; a release version must be canonical.
    let cleaned = value.strip_prefix(['v', 'V']).unwrap_or(value);
    Version::parse(cleaned).ok()
}

pub fn latest_release(releases: &[Value], current: &str, channel: &str) -> Result<Option<Value>, String> {
    if !["preview", "stable"].contains(&channel) || valid_version(current).is_none() {
        return Err("Invalid update settings".into());
    }
    let current = valid_version(current).unwrap();
    let mut best: Option<(Version, Value)> = None;
    for release in releases {
        let tag = release.get("tag_name").and_then(|value| value.as_str()).unwrap_or("");
        let version = match tag.strip_prefix('v').and_then(valid_version) {
            Some(version) if tag == format!("v{version}") => version,
            _ => continue,
        };
        if release.get("draft").and_then(|value| value.as_bool()) == Some(true) {
            continue;
        }
        let prerelease = release.get("prerelease").and_then(|value| value.as_bool()) == Some(true)
            || !version.pre.is_empty();
        if channel != "preview" && prerelease {
            continue;
        }
        if version <= current {
            continue;
        }
        if best.as_ref().map(|(known, _)| version > *known).unwrap_or(true) {
            best = Some((version, release.clone()));
        }
    }
    Ok(best.map(|(_, release)| release))
}

pub fn installer_names(version: &str, platform: &str, arch: &str, package_type: &str) -> Vec<String> {
    match (platform, arch) {
        ("win32", "x64") => vec![format!("Freehand-Setup-{version}.exe")],
        ("darwin", "arm64") => vec![format!("Freehand-{version}-arm64.dmg")],
        ("darwin", "x64") => vec![format!("Freehand-{version}.dmg")],
        ("linux", "x64") => match package_type {
            "deb" => vec![format!("freehand-desktop_{version}_amd64.deb")],
            "rpm" => vec![format!("freehand-desktop-{version}.x86_64.rpm")],
            _ => vec![format!("Freehand-{version}.AppImage")],
        },
        _ => Vec::new(),
    }
}

pub fn installer_url(release: &Value, platform: &str, arch: &str, package_type: &str) -> Option<String> {
    let tag = release.get("tag_name").and_then(|value| value.as_str())?;
    let version = tag.strip_prefix('v')?;
    let assets = release.get("assets").and_then(|value| value.as_array());
    for name in installer_names(version, platform, arch, package_type) {
        let url = format!("{RELEASES}/download/{tag}/{name}");
        let official = assets
            .map(|list| {
                list.iter().any(|asset| {
                    asset.get("name").and_then(|value| value.as_str()) == Some(name.as_str())
                        && asset.get("browser_download_url").and_then(|value| value.as_str())
                            == Some(url.as_str())
                })
            })
            .unwrap_or(false);
        if official {
            return Some(url);
        }
    }
    None
}

// What the shell offers for a found release: never an installer of another architecture or from another host.
pub fn decide(release: &Value, target: &Target) -> Decision {
    if target.platform == "win32"
        && installer_url(release, target.platform, target.arch, &target.package_type).is_none()
    {
        return Decision::Unavailable(
            "No matching Windows installer is available. Update local builds from source.".into(),
        );
    }
    let reason = match target.platform {
        "win32" => "Windows updates require manual installation.",
        "darwin" => "This build updates by replacing the app with the downloaded installer.",
        _ => "This package updates by installing the downloaded package manually.",
    };
    Decision::Manual {
        url: installer_url(release, target.platform, target.arch, &target.package_type),
        reason,
    }
}

fn manual(app: &tauri::AppHandle, release: &Value, url: Option<String>, reason: &str) -> Value {
    let tag = release.get("tag_name").and_then(|value| value.as_str()).unwrap_or("");
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let detail = format!(
        "{reason}\n{}",
        if url.is_some() {
            "Download the installer for this computer, then install it manually."
        } else {
            "No matching installer was found. Open the release page to review supported platforms."
        }
    );
    let primary = if url.is_some() { "Open installer download" } else { "Open release page" };
    let go = app
        .dialog()
        .message(format!("{} {version} is available\n\n{detail}", crate::package::PRODUCT_NAME))
        .title(crate::package::PRODUCT_NAME)
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(primary.into(), "Later".into()))
        .blocking_show();
    if !go {
        return json!({ "message": "Update postponed." });
    }
    let target = url.unwrap_or_else(|| format!("{RELEASES}/tag/{tag}"));
    let _ = app.opener().open_url(target, None::<&str>);
    json!({ "message": format!("Opened the official download. Finish tasks and close {} before replacing the app.",
        crate::package::PRODUCT_NAME) })
}

fn package_type(app: &tauri::AppHandle) -> String {
    if let Ok(appimage) = std::env::var("APPIMAGE") {
        if !appimage.is_empty() {
            return "AppImage".into();
        }
    }
    tauri::Manager::path(app)
        .resource_dir()
        .ok()
        .and_then(|dir| std::fs::read_to_string(dir.join("package-type")).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

pub fn development() -> bool {
    cfg!(debug_assertions)
}

pub fn check_updates_blocking(app: &tauri::AppHandle) -> Value {
    let channel = crate::package::update_channel();
    let target = Target::current(package_type(app));
    let releases = match published_releases(&channel) {
        Ok(releases) => releases,
        Err(_) => return json!({ "message": FAILED }),
    };
    let release = match latest_release(&releases, &crate::package::version(), &channel) {
        Ok(Some(release)) => release,
        Ok(None) => return json!({ "message": format!("You're up to date on the {channel} channel.") }),
        Err(_) => return json!({ "message": FAILED }),
    };
    match decide(&release, &target) {
        Decision::Unavailable(message) => json!({ "message": message }),
        Decision::Manual { url, reason } => manual(app, &release, url, reason),
    }
}

pub async fn check_updates(app: tauri::AppHandle) -> Value {
    if development() {
        return json!({ "message": "Updates are available in installed releases, not development builds." });
    }
    let worker = app.clone();
    let shell = tauri::Manager::state::<crate::Shell>(&app);
    let _guard = shell.updates.lock().await;
    match tauri::async_runtime::spawn_blocking(move || check_updates_blocking(&worker)).await {
        Ok(result) => result,
        Err(_) => json!({ "message": FAILED }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://github.com/microsoft/FreeHand/releases";

    fn release(version: &str) -> Value {
        let names = [
            format!("Freehand-{version}-arm64.dmg"),
            format!("Freehand-{version}.dmg"),
            format!("Freehand-{version}.AppImage"),
            format!("freehand-desktop_{version}_amd64.deb"),
            format!("freehand-desktop-{version}.x86_64.rpm"),
            format!("Freehand-Setup-{version}.exe"),
        ];
        let assets: Vec<Value> = names
            .iter()
            .map(|name| json!({ "name": name, "browser_download_url": format!("{BASE}/download/v{version}/{name}") }))
            .collect();
        json!({ "tag_name": format!("v{version}"), "draft": false, "prerelease": true, "assets": assets })
    }

    fn target(platform: &'static str, arch: &'static str, package_type: &str) -> Target {
        Target { platform, arch, package_type: package_type.into() }
    }

    #[test]
    fn preview_discovers_numeric_prereleases_and_stable_excludes_previews_and_drafts() {
        let mut draft = release("2.0.0");
        draft["draft"] = json!(true);
        let mut stable = release("0.8.0");
        stable["prerelease"] = json!(false);
        let mut beta = release("3.0.0-beta.1");
        beta["prerelease"] = json!(false);
        let mut other = release("0.3.0");
        other["tag_name"] = json!("other-tag");
        let versions = vec![release("0.10.0"), release("0.9.0"), draft, stable, beta, other];
        let tag = |found: Option<Value>| found.map(|release| release["tag_name"].as_str().unwrap().to_owned());
        assert_eq!(tag(latest_release(&versions, "0.1.1", "preview").unwrap()), Some("v3.0.0-beta.1".into()));
        assert_eq!(tag(latest_release(&versions[..4], "0.1.1", "preview").unwrap()), Some("v0.10.0".into()));
        assert_eq!(tag(latest_release(&versions, "0.1.1", "stable").unwrap()), Some("v0.8.0".into()));
        assert_eq!(latest_release(&[release("0.1.1"), release("0.1.0")], "0.1.1", "preview").unwrap(), None);
        assert!(latest_release(&[], "invalid", "stable").is_err());
        assert!(latest_release(&[], "0.1.1", "unknown").is_err());
    }

    #[test]
    fn manual_links_select_the_exact_architecture_and_package_only_from_the_official_host() {
        let found = release("0.2.0");
        let url = |platform, arch, package_type| installer_url(&found, platform, arch, package_type);
        assert!(url("darwin", "arm64", "").unwrap().ends_with("-arm64.dmg"));
        assert!(url("darwin", "x64", "").unwrap().ends_with("0.2.0.dmg"));
        assert!(url("linux", "x64", "deb").unwrap().ends_with("_amd64.deb"));
        assert!(url("linux", "x64", "AppImage").unwrap().ends_with(".AppImage"));
        assert!(url("linux", "x64", "rpm").unwrap().ends_with(".x86_64.rpm"));
        assert_eq!(url("linux", "arm64", ""), None);
        let mut malicious = release("0.2.0");
        for asset in malicious["assets"].as_array_mut().unwrap() {
            asset["browser_download_url"] = json!("https://example.invalid/installer");
        }
        assert_eq!(installer_url(&malicious, "darwin", "arm64", ""), None);
    }

    #[test]
    fn windows_offers_only_the_official_x64_installer_and_never_another_platform() {
        let found = release("0.2.0");
        match decide(&found, &target("win32", "x64", "")) {
            Decision::Manual { url: Some(url), .. } => {
                assert_eq!(url, format!("{BASE}/download/v0.2.0/Freehand-Setup-0.2.0.exe"))
            }
            other => panic!("unexpected decision: {other:?}"),
        }
        let mut tampered = release("0.2.0");
        let assets = tampered["assets"].as_array_mut().unwrap();
        assets.last_mut().unwrap()["browser_download_url"] = json!("https://example.invalid/Freehand-Setup-0.2.0.exe");
        assert!(matches!(decide(&tampered, &target("win32", "x64", "")), Decision::Unavailable(_)));
        assert_eq!(installer_url(&found, "win32", "arm64", ""), None);
    }

    #[test]
    fn unsupported_packages_open_the_release_page_instead_of_another_architecture() {
        let found = release("0.2.0");
        let manual_reason = "This package updates by installing the downloaded package \
                             manually.";
        assert_eq!(decide(&found, &target("linux", "arm64", "")), Decision::Manual { url: None, reason: manual_reason });
        let mut no_rpm = release("0.2.0");
        no_rpm["assets"].as_array_mut().unwrap().retain(|asset| {
            !asset["name"].as_str().unwrap().ends_with(".rpm")
        });
        assert_eq!(decide(&no_rpm, &target("linux", "x64", "rpm")),
            Decision::Manual { url: None, reason: manual_reason });
        assert!(matches!(decide(&found, &target("darwin", "arm64", "")),
            Decision::Manual { url: Some(url), .. } if url.ends_with("-arm64.dmg")));
    }
}
