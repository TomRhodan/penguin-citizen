//! Persistent Remote Deck settings (`~/.config/penguin-citizen/deck.json`).
//!
//! Kept separate from `config.json` because frontend full-config saves can
//! overwrite fields in that file.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const DEFAULT_PORT: u16 = 2943;

fn default_port() -> u16 {
    DEFAULT_PORT
}

/// A tablet/phone that completed pairing. Only the token hash is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub token_sha256: String,
    pub paired_at: DateTime<Utc>,
    #[serde(default)]
    pub last_seen: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckSettings {
    pub enabled: bool,
    pub actions_enabled: bool,
    pub port: u16,
    pub bind_addr: Option<IpAddr>,
    pub public_host: Option<String>,
    pub devices: Vec<PairedDevice>,
}

impl Default for DeckSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            actions_enabled: false,
            port: default_port(),
            bind_addr: None,
            public_host: None,
            devices: Vec::new(),
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("penguin-citizen").join("deck.json"))
}

/// Loads settings from `path`. Missing or corrupt files give the defaults.
pub fn load_from(path: &Path) -> DeckSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            log::warn!("deck: {} is corrupt, using defaults: {e}", path.display());
            DeckSettings::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DeckSettings::default(),
        Err(e) => {
            log::warn!("deck: cannot read {}, using defaults: {e}", path.display());
            DeckSettings::default()
        }
    }
}

/// Atomically writes settings to `path` (temp file + rename).
pub fn save_to(path: &Path, s: &DeckSettings) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid settings path {}", path.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    let json = serde_json::to_string_pretty(s).map_err(|e| format!("serialize deck settings: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), path.display())
    })
}

pub fn load() -> DeckSettings {
    match settings_path() {
        Some(p) => load_from(&p),
        None => {
            log::warn!("deck: no config dir, using default settings");
            DeckSettings::default()
        }
    }
}

pub fn save(s: &DeckSettings) -> Result<(), String> {
    let p = settings_path().ok_or_else(|| "no config directory available".to_string())?;
    save_to(&p, s)
}

/// The live deck settings plus the file they persist to. Shared by the deck
/// server, the sessions and (Task 7) the settings commands.
#[derive(Debug)]
pub struct DeckSettingsStore {
    path: PathBuf,
    current: std::sync::Mutex<DeckSettings>,
}

impl DeckSettingsStore {
    /// Loads `path` (defaults when missing or corrupt).
    pub fn open(path: PathBuf) -> Self {
        let current = std::sync::Mutex::new(load_from(&path));
        Self { path, current }
    }

    /// Opens `~/.config/penguin-citizen/deck.json`.
    pub fn open_default() -> Result<Self, String> {
        settings_path()
            .map(Self::open)
            .ok_or_else(|| "no config directory available".to_string())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, DeckSettings> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A copy of the current settings.
    pub fn get(&self) -> DeckSettings {
        self.lock().clone()
    }

    /// Applies `edit` and saves. All or nothing: on a save error the change
    /// is rolled back and the error returned.
    pub fn update<T>(&self, edit: impl FnOnce(&mut DeckSettings) -> T) -> Result<T, String> {
        let mut current = self.lock();
        let mut next = current.clone();
        let out = edit(&mut next);
        save_to(&self.path, &next)?;
        *current = next;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub/deck.json");
        let s = DeckSettings {
            enabled: true,
            actions_enabled: true,
            port: 4000,
            bind_addr: Some("192.168.1.5".parse().unwrap()),
            public_host: Some("deck.example.org".into()),
            devices: vec![PairedDevice {
                id: "d1".into(),
                name: "Tablet".into(),
                token_sha256: "ab".repeat(32),
                paired_at: Utc::now(),
                last_seen: Some(Utc::now()),
            }],
        };
        save_to(&path, &s).unwrap();
        assert_eq!(load_from(&path), s);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn missing_file_gives_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_from(&tmp.path().join("nope.json"));
        assert_eq!(s.port, 2943);
        assert!(!s.enabled && !s.actions_enabled);
        assert!(s.devices.is_empty());
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("deck.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_from(&path), DeckSettings::default());
    }

    #[test]
    fn store_updates_and_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("deck.json");
        let store = DeckSettingsStore::open(path.clone());
        assert_eq!(store.get(), DeckSettings::default());
        let port = store.update(|s| {
            s.port = 4100;
            s.port
        });
        assert_eq!(port, Ok(4100));
        assert_eq!(store.get().port, 4100);
        assert_eq!(load_from(&path).port, 4100);
    }

    #[test]
    fn store_rolls_back_when_save_fails() {
        let tmp = tempfile::tempdir().unwrap();
        // the parent "directory" is a file, so saving fails
        let blocker = tmp.path().join("file");
        std::fs::write(&blocker, "x").unwrap();
        let store = DeckSettingsStore::open(blocker.join("deck.json"));
        assert!(store.update(|s| s.port = 4100).is_err());
        assert_eq!(store.get().port, DEFAULT_PORT);
    }

    #[test]
    fn partial_file_fills_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("deck.json");
        std::fs::write(&path, r#"{"enabled": true}"#).unwrap();
        let s = load_from(&path);
        assert!(s.enabled);
        assert_eq!(s.port, 2943);
    }
}
