use std::path::PathBuf;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Folder danych launchera: %APPDATA%\.rustlauncher
pub fn root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".rustlauncher")
}

/// Client ID aplikacji Rust Launcher zarejestrowanej w Azure.
/// Nie jest tajny: każdy launcher ma swój wbudowany w program.
pub const DEFAULT_CLIENT_ID: &str = "7031958b-2e6d-4288-a299-2600c3321ddc";

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// Własny Client ID z Azure (opcjonalnie; pusty = wbudowany)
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

impl Config {
    /// Client ID używany do logowania: własny, jeśli ustawiony, inaczej wbudowany.
    pub fn client_id(&self) -> String {
        match self.client_id.trim() {
            "" => DEFAULT_CLIENT_ID.to_string(),
            own => own.to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_falls_back_to_builtin() {
        let mut cfg = Config::default();
        assert_eq!(cfg.client_id(), DEFAULT_CLIENT_ID);
        cfg.client_id = "   ".into();
        assert_eq!(cfg.client_id(), DEFAULT_CLIENT_ID);
        cfg.client_id = " abc ".into();
        assert_eq!(cfg.client_id(), "abc");
        // Stary config.json bez pola client_id też działa
        let old: Config = serde_json::from_str(r#"{"ram_mb":2048}"#).unwrap();
        assert_eq!(old.client_id(), DEFAULT_CLIENT_ID);
    }
}
