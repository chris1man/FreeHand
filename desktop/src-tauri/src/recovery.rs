// A last-mile write-ahead copy for renderer changes made while the local HTTP service is unavailable.
use serde_json::{Map, Value};
use std::path::Path;

fn allowed(key: &str) -> bool {
    key.starts_with("freehand.") || ["folded", "next", "noside"].contains(&key)
}

pub fn read(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| if value.is_object() { value.as_object().cloned() } else { None })
        .unwrap_or_default()
}

fn write(path: &Path, data: &Map<String, Value>) -> Result<(), String> {
    let encoded = serde_json::to_string(&Value::Object(data.clone())).map_err(|error| error.to_string())?;
    if encoded.len() > 96_000_000 {
        return Err("Draft recovery storage exceeds 96 MB".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = std::path::PathBuf::from(temporary);
    std::fs::write(&temporary, encoded).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temporary, path).map_err(|error| error.to_string())
}

pub fn save(path: &Path, changes: &Map<String, Value>) -> Result<(), String> {
    let mut data = read(path);
    for (key, value) in changes {
        if !allowed(key) || key.chars().count() > 200 {
            return Err("Invalid UI preference key".into());
        }
        match value.as_object() {
            Some(parts) => {
                let mut merged = data.get(key).and_then(|value| value.as_object().cloned()).unwrap_or_default();
                for (part, entry) in parts {
                    merged.insert(part.clone(), entry.clone());
                }
                data.insert(key.clone(), Value::Object(merged));
            }
            None => {
                data.insert(key.clone(), value.clone());
            }
        }
    }
    write(path, &data)
}

pub fn ack(path: &Path, changes: &Map<String, Value>) -> Result<(), String> {
    let mut data = read(path);
    for (key, value) in changes {
        let current = data.get(key).and_then(|value| value.as_object().cloned());
        match (value.as_object(), current) {
            (Some(parts), Some(mut current)) => {
                for (part, entry) in parts {
                    if current.get(part) == Some(entry) {
                        current.remove(part);
                    }
                }
                if current.is_empty() {
                    data.remove(key);
                } else {
                    data.insert(key.clone(), Value::Object(current));
                }
            }
            _ => {
                if data.get(key) == Some(value) {
                    data.remove(key);
                }
            }
        }
    }
    write(path, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("freehand-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("recovery.json")
    }

    #[test]
    fn saves_merges_and_acknowledges_what_the_service_took() {
        let path = file("merge");
        save(&path, serde_json::json!({ "freehand.drafts": { "a": "first", "b": "other" },
                                        "freehand.sideWidth": "300" }).as_object().unwrap()).unwrap();
        save(&path, serde_json::json!({ "freehand.drafts": { "a": "latest" } }).as_object().unwrap()).unwrap();
        ack(&path, serde_json::json!({ "freehand.drafts": { "a": "first", "b": "other" },
                                       "freehand.sideWidth": "300" }).as_object().unwrap()).unwrap();
        assert_eq!(read(&path), serde_json::json!({ "freehand.drafts": { "a": "latest" } })
            .as_object().unwrap().clone());
        ack(&path, serde_json::json!({ "freehand.drafts": { "a": "latest" } }).as_object().unwrap()).unwrap();
        assert!(read(&path).is_empty());
    }

    #[test]
    fn refuses_keys_outside_the_page_preferences() {
        let path = file("keys");
        assert!(save(&path, serde_json::json!({ "credentials": "forbidden" }).as_object().unwrap()).is_err());
        let long = format!("freehand.{}", "x".repeat(250));
        assert!(save(&path, serde_json::json!({ long: "x" }).as_object().unwrap()).is_err());
        assert!(save(&path, serde_json::json!({ "folded": { "p": true } }).as_object().unwrap()).is_ok());
    }

    #[test]
    fn a_broken_file_reads_as_empty() {
        let path = file("broken");
        std::fs::write(&path, "nope").unwrap();
        assert!(read(&path).is_empty());
    }
}
