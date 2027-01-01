// Where the shell keeps its own files. Electron kept them in <appData>/Freehand; the same folder is used here so
// the remembered window, last folder and shortcuts survive the move to Tauri. FREEHAND_HOME and ~/.freehand stay
// the CLI's, untouched.
use std::path::PathBuf;

pub fn user_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FREEHAND_DESKTOP_USER_DATA") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    let base = if cfg!(target_os = "linux") {
        dirs::config_dir()
    } else {
        dirs::data_dir()
    };
    base.unwrap_or_else(std::env::temp_dir).join(crate::package::PRODUCT_NAME)
}

pub fn state_path() -> PathBuf {
    user_data_dir().join("state.json")
}

pub fn recovery_path() -> PathBuf {
    user_data_dir().join("draft-recovery.json")
}

pub fn home_dir() -> PathBuf {
    match std::env::var_os("FREEHAND_HOME") {
        Some(home) if !home.is_empty() => PathBuf::from(home),
        _ => dirs::home_dir().unwrap_or_else(std::env::temp_dir).join(".freehand"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_folder_is_named_after_the_desktop_product() {
        if std::env::var_os("FREEHAND_DESKTOP_USER_DATA").is_none() {
            assert_eq!(user_data_dir().file_name().and_then(|name| name.to_str()), Some("Freehandt"));
        }
    }
}
