use std::path::PathBuf;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Folder danych launchera: %APPDATA%\.rustlauncher
pub fn root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".rustlauncher")
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// Client ID aplikacji z Azure (wymagany do logowania Microsoft)
    pub client_id: String,
    pub ram_mb: u32,
    pub show_snapshots: bool,
    pub show_old: bool,
    pub last_version: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            ram_mb: 4096,
            show_snapshots: false,
            show_old: false,
            last_version: None,
        }
    }
}

pub fn load_json<T: DeserializeOwned>(name: &str) -> Option<T> {
    let text = std::fs::read_to_string(root().join(name)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_json<T: Serialize>(name: &str, value: &T) {
    let dir = root();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = std::fs::write(dir.join(name), text);
    }
}

pub fn remove_file(name: &str) {
    let _ = std::fs::remove_file(root().join(name));
}
