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
    #[serde(flatten)]
    pub behavior: Behavior,
    /// Hide her while a full-screen app is in front (off: she stays over it).
    pub hide_for_fullscreen: bool,
    pub voice: Voice,
}

/// How her voicelines play (tray → Voice).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub mute: bool,
    /// In percent.
    pub volume: u8,
    /// Whether she stays silent between `quiet_from` and `quiet_to` ("HH:MM", may span midnight).
    pub quiet_hours: bool,
    pub quiet_from: String,
    pub quiet_to: String,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { mute: false, volume: 75, quiet_hours: false, quiet_from: "22:00".into(), quiet_to: "07:00".into() }
    }
}

/// What the page needs to know about how she behaves; sent to it whenever it changes.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Behavior {
    /// Whether she walks around (and climbs) on her own.
    pub walk: bool,
    /// Whether she falls when dropped in mid-air, onto a window edge or the bottom of the screen.
    pub gravity: bool,
    /// How often she does things on her own.
    pub activity: Activity,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Activity {
    Calm,
    Normal,
    Lively,
}

impl Default for Behavior {
    fn default() -> Self {
        Behavior { walk: true, gravity: true, activity: Activity::Normal }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings { character: None, behavior: Behavior::default(), hide_for_fullscreen: false, voice: Voice::default() }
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

/// Change the saved settings: load, apply `change`, save.
pub fn update(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let mut settings = load(app);
    change(&mut settings);
    save(app, &settings)?;
    Ok(settings)
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = file(app)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string(settings).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_older_settings_file_and_fills_in_the_rest() {
        let old: Settings = toml::from_str("character = \"luka\"\nwalk = false\n").unwrap();
        assert_eq!(old.character.as_deref(), Some("luka"));
        assert!(!old.behavior.walk);
        assert!(old.behavior.gravity);
        assert!(old.behavior.activity == Activity::Normal);
        assert!(!old.hide_for_fullscreen);
        assert!(!old.voice.mute && !old.voice.quiet_hours && old.voice.volume == 75);
    }

    #[test]
    fn saves_and_reads_back_every_setting() {
        let mut s = Settings::default();
        s.behavior.activity = Activity::Lively;
        s.hide_for_fullscreen = true;
        s.voice.volume = 25;
        s.voice.quiet_from = "23:30".into();
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert!(back.behavior.activity == Activity::Lively && back.hide_for_fullscreen && back.behavior.walk);
        assert!(back.voice.volume == 25 && back.voice.quiet_from == "23:30" && back.voice.quiet_to == "07:00");
    }
}
