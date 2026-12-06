//! The user's choices, saved in `<app data>/settings.toml`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The chosen character's id; `None` means the built-in one.
    pub character: Option<String>,
    /// Whether she walks around on her own.
    pub walk: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { character: None, walk: true }
    }
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.toml"))
}

/// The saved settings, or the defaults if there are none or the file is damaged.
pub fn load(app: &AppHandle) -> Settings {
    file(app)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = file(app)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string(settings).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}
