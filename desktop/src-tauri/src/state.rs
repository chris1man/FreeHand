// What the app keeps between starts: the folder last worked in, where the window was, its shortcuts and the
// session it showed. The file is the Electron shell's state.json, so nothing is lost by the move.
use serde_json::{Map, Value};
use std::path::Path;

pub fn read_state() -> Map<String, Value> {
    read_state_from(&crate::paths::state_path())
}

pub fn read_state_from(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

pub fn remember(changes: Map<String, Value>) {
    remember_at(&crate::paths::state_path(), changes)
}

pub fn remember_at(path: &Path, changes: Map<String, Value>) {
    let mut state = read_state_from(path);
    for (key, value) in changes {
        state.insert(key, value);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("{}\n", Value::Object(state)));
}

pub fn is_folder(folder: &Value) -> bool {
    folder.as_str().map(|path| Path::new(path).is_dir()).unwrap_or(false)
}

pub fn selected_folder() -> Option<String> {
    selected_folder_at(&crate::paths::state_path())
}

pub fn selected_folder_at(path: &Path) -> Option<String> {
    match read_state_from(path).get("folder") {
        Some(value) if is_folder(value) => value.as_str().map(str::to_owned),
        _ => None,
    }
}

// The server still needs a real directory to start in, even when no project was chosen.
pub fn last_folder() -> String {
    last_folder_at(&crate::paths::state_path())
}

pub fn last_folder_at(path: &Path) -> String {
    selected_folder_at(path).unwrap_or_else(|| {
        dirs::home_dir().unwrap_or_default().to_string_lossy().into_owned()
    })
}

// `None` is "No project" and is remembered as null; a path must be an existing directory to replace the selection.
pub fn remember_folder(folder: Option<String>) {
    remember_folder_at(&crate::paths::state_path(), folder);
}

pub fn remember_folder_at(path: &Path, folder: Option<String>) {
    let mut changes = Map::new();
    match folder {
        None => changes.insert("folder".into(), Value::Null),
        Some(chosen) if Path::new(&chosen).is_dir() => changes.insert("folder".into(), Value::String(chosen)),
        _ => None,
    };
    if !changes.is_empty() {
        remember_at(path, changes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("freehand-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("state.json")
    }

    #[test]
    fn remembers_and_reads_back_an_object() {
        let path = temp("roundtrip");
        let mut changes = Map::new();
        changes.insert("session".into(), Value::String("#session/s1".into()));
        remember_at(&path, changes);
        assert_eq!(read_state_from(&path)["session"], "#session/s1");
        let mut more = Map::new();
        more.insert("bounds".into(), serde_json::json!({ "x": 10, "y": 20, "width": 800, "height": 600 }));
        remember_at(&path, more);
        let state = read_state_from(&path);
        assert_eq!(state["session"], "#session/s1", "a later write keeps what was there");
        assert_eq!(state["bounds"]["width"], 800);
    }

    #[test]
    fn a_missing_or_broken_state_file_is_an_empty_state() {
        let path = temp("broken");
        assert!(read_state_from(&path).is_empty());
        std::fs::write(&path, "not json").unwrap();
        assert!(read_state_from(&path).is_empty());
        std::fs::write(&path, "[1, 2]").unwrap();
        assert!(read_state_from(&path).is_empty(), "only an object is a state");
    }

    #[test]
    fn only_an_existing_directory_is_a_folder() {
        let dir = std::env::temp_dir().join(format!("freehand-state-folder-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert!(is_folder(&Value::String(dir.to_string_lossy().into_owned())));
        assert!(!is_folder(&Value::String(format!("{}-missing", dir.display()))));
        assert!(!is_folder(&Value::Null));
        assert!(!is_folder(&serde_json::json!(42)));
    }

    #[test]
    fn no_project_is_remembered_as_null_and_a_missing_folder_keeps_the_last_selection() {
        let path = temp("project");
        let dir = std::env::temp_dir().join(format!("freehand-state-project-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let project = dir.to_string_lossy().into_owned();
        assert_eq!(selected_folder_at(&path), None);
        remember_folder_at(&path, Some(project.clone()));
        assert_eq!(selected_folder_at(&path), Some(project.clone()));
        assert_eq!(last_folder_at(&path), project);
        remember_folder_at(&path, Some(format!("{project}-gone")));
        assert_eq!(selected_folder_at(&path), Some(project), "an invalid folder cannot replace the last selection");
        remember_folder_at(&path, None);
        assert_eq!(read_state_from(&path).get("folder"), Some(&Value::Null));
        assert_eq!(selected_folder_at(&path), None);
        assert_ne!(last_folder_at(&path), "null", "No project is not a directory called null");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
