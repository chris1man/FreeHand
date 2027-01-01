// Custom shortcuts are validated once here, in the same shape the page's Settings writes, and turned into the
// window's key map (Windows/Linux) or the menu's accelerators (macOS).
use serde_json::{Map, Value};

pub const ALLOWED: [&str; 10] = ["new", "switcher", "settings", "sidebar", "files", "git", "terminal", "tasks",
    "health", "panel"];
const RESERVED: [&str; 10] = ["Mod+Q", "Mod+W", "Mod+R", "Mod+L", "Mod+T", "Mod+C", "Mod+V", "Mod+X", "Mod+Z",
    "Mod+A"];
const INVALID: &str = "Invalid or conflicting shortcut";

fn valid_combo(value: &str) -> bool {
    if !value.contains('+') {
        return false;
    }
    let mut rest = value;
    for prefix in ["Mod+", "Alt+", "Shift+"] {
        if let Some(stripped) = rest.strip_prefix(prefix) {
            rest = stripped;
        }
    }
    let mut chars = rest.chars();
    matches!((chars.next(), chars.next()), (Some(key), None)
        if key.is_ascii_uppercase() || key.is_ascii_digit() || ",./;`=-".contains(key))
}

pub fn validate(keys: &Map<String, Value>) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for (name, value) in keys {
        if !ALLOWED.contains(&name.as_str()) {
            return Err(INVALID.into());
        }
        let value = value.as_str().ok_or(INVALID)?;
        if !valid_combo(value) || RESERVED.contains(&value) || !seen.insert(value.to_owned()) {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Tell(&'static str),
    Workbench(&'static str),
    OpenFolder,
    DevTools,
}

impl Action {
    pub fn label(&self) -> String {
        match self {
            Action::Tell(name) => (*name).to_owned(),
            Action::Workbench(name) => format!("workbench:{name}"),
            Action::OpenFolder => "open-folder".into(),
            Action::DevTools => "devtools".into(),
        }
    }
}

fn combo(shortcuts: &Map<String, Value>, name: &str, fallback: &str) -> String {
    let value = shortcuts.get(name).and_then(|value| value.as_str()).unwrap_or(fallback);
    value.replace("CmdOrCtrl", "Mod").to_lowercase()
}

// Without a native menu bar the accelerators live on the window. The page must not see these keystrokes twice.
pub fn window_actions(shortcuts: &Map<String, Value>) -> Vec<(String, Action)> {
    let mut keys = vec![
        (combo(shortcuts, "new", "Mod+N"), Action::Tell("new")),
        (combo(shortcuts, "switcher", "Mod+K"), Action::Tell("find")),
        (combo(shortcuts, "settings", "Mod+,"), Action::Tell("settings")),
        (combo(shortcuts, "sidebar", "Mod+B"), Action::Tell("sidebar")),
    ];
    for (name, fallback) in [("files", "Alt+1"), ("git", "Alt+2"), ("terminal", "Alt+3"), ("tasks", "Alt+4"),
        ("health", "Alt+5")] {
        keys.push((combo(shortcuts, name, fallback), Action::Workbench(name)));
    }
    keys.push(("mod+o".into(), Action::OpenFolder));
    keys.push(("mod+shift+i".into(), Action::DevTools));
    keys
}

// macOS keeps its native menu; its items carry the same custom accelerators.
pub fn menu_accelerator(shortcuts: &Map<String, Value>, name: &str, fallback: &str) -> String {
    let value = shortcuts.get(name).and_then(|value| value.as_str()).unwrap_or(fallback);
    value.replace("Mod", "CmdOrCtrl")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pairs: &[(&str, &str)]) -> Map<String, Value> {
        pairs.iter().map(|(name, value)| (name.to_string(), Value::String(value.to_string()))).collect()
    }

    #[test]
    fn accepts_the_shapes_settings_writes() {
        assert!(validate(&keys(&[("new", "Mod+Shift+N"), ("settings", "Alt+,"), ("files", "Alt+1"),
            ("health", "Mod+9")])).is_ok());
        assert!(validate(&keys(&[])).is_ok());
    }

    #[test]
    fn refuses_unknown_names_reserved_combos_duplicates_and_bare_keys() {
        for bad in [
            vec![("unknown", "Mod+U")],
            vec![("new", "Mod+Q")],
            vec![("new", "K")],
            vec![("new", "Shift+Mod+N")],
            vec![("new", "Mod+n")],
            vec![("new", "Mod+F13")],
            vec![("new", "Mod+K"), ("switcher", "Mod+K")],
        ] {
            assert!(validate(&keys(&bad)).is_err(), "{bad:?}");
        }
        let mut wrong_type = Map::new();
        wrong_type.insert("new".into(), Value::Bool(true));
        assert!(validate(&wrong_type).is_err());
    }

    #[test]
    fn window_keys_follow_the_custom_shortcuts_with_defaults_for_the_rest() {
        let actions = window_actions(&keys(&[("new", "Mod+Shift+N"), ("files", "Alt+F")]));
        let find = |combo: &str| actions.iter().find(|(pressed, _)| pressed == combo).map(|(_, a)| a.clone());
        assert_eq!(find("mod+shift+n"), Some(Action::Tell("new")));
        assert_eq!(find("alt+f"), Some(Action::Workbench("files")));
        assert_eq!(find("mod+k"), Some(Action::Tell("find")));
        assert_eq!(find("alt+2"), Some(Action::Workbench("git")));
        assert_eq!(find("mod+o"), Some(Action::OpenFolder));
        assert_eq!(find("mod+shift+i"), Some(Action::DevTools));
        assert_eq!(find("mod+n"), None, "a custom shortcut replaces its default");
    }

    #[test]
    fn mac_menu_accelerators_spell_the_modifier_as_cmdorctrl() {
        assert_eq!(menu_accelerator(&keys(&[("new", "Mod+Shift+N")]), "new", "Mod+N"), "CmdOrCtrl+Shift+N");
        assert_eq!(menu_accelerator(&keys(&[]), "new", "Mod+N"), "CmdOrCtrl+N");
        assert_eq!(menu_accelerator(&keys(&[]), "files", "Alt+1"), "Alt+1");
    }
}
