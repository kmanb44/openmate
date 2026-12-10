//! The user's choices, saved in `<app data>/settings.toml`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::voice;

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
    /// Whether the welcome window has been shown (it opens once, then lives under tray → Help).
    pub welcomed: bool,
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
    /// How smoothly she moves, against how much of the computer she uses.
    pub performance: Performance,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Performance {
    Saver,
    Balanced,
    Smoothest,
}

impl Performance {
    /// How often she checks the window she sits on, in milliseconds. macOS reports window moves
    /// less evenly, so Balanced checks twice as often there (under 2% of one core on an M3 Air).
    /// On Windows a check is a few cheap calls, so Smoothest checks every millisecond.
    pub fn follow_ms(self) -> u64 {
        match self {
            Performance::Saver => 32,
            Performance::Balanced if cfg!(target_os = "macos") => 4,
            Performance::Balanced => 8,
            Performance::Smoothest if cfg!(windows) => 1,
            Performance::Smoothest => 4,
        }
    }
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
        Behavior { walk: true, gravity: true, activity: Activity::Normal, performance: Performance::Balanced }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            character: None,
            behavior: Behavior::default(),
            hide_for_fullscreen: false,
            voice: Voice::default(),
            welcomed: false,
        }
    }
}

pub fn file(app: &AppHandle) -> Result<PathBuf, String> {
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

/// Whether there is a settings file that cannot be read.
pub fn damaged(app: &AppHandle) -> bool {
    let text = file(app).ok().and_then(|path| fs::read_to_string(path).ok());
    text.is_some_and(|text| toml::from_str::<Settings>(&text).is_err())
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
    // People edit this file by hand. Never overwrite one with a typo: keep a copy to fix.
    if let Ok(old) = fs::read_to_string(&path) {
        if toml::from_str::<Settings>(&old).is_err() {
            let _ = fs::write(path.with_file_name("settings.damaged.toml"), old);
        }
    }
    let text = toml::to_string(settings).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

/// What is wrong with the settings file as written, in words for whoever just edited it.
pub fn problem(text: &str) -> Option<String> {
    let settings: Settings = match toml::from_str(text) {
        Ok(settings) => settings,
        Err(e) => return Some(format!("OpenMate uses its default settings until this is fixed.\n\n{e}")),
    };
    let voice = settings.voice;
    (!voice::is_time(&voice.quiet_from) || !voice::is_time(&voice.quiet_to)).then(|| {
        format!(
            "Quiet hours need times like 22:00 (24-hour clock), but it says “{}” to “{}”. Until this is fixed, there are no quiet hours.",
            voice.quiet_from, voice.quiet_to
        )
    })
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
        assert!(old.behavior.performance == Performance::Balanced && !old.welcomed);
    }

    #[test]
    fn explains_mistakes_in_a_hand_edited_file() {
        assert_eq!(problem(""), None);
        assert_eq!(problem("[voice]\nquiet_from = \"23:30\"\nquiet_to = \"6:00\"\n"), None);
        assert!(problem("[voice\nquiet_from = \"23:30\"\n").unwrap().contains("default settings"));
        assert!(problem("[voice]\nquiet_from = \"25:00\"\n").unwrap().contains("“25:00”"));
    }

    #[test]
    fn saves_and_reads_back_every_setting() {
        let mut s = Settings::default();
        s.behavior.activity = Activity::Lively;
        s.hide_for_fullscreen = true;
        s.voice.volume = 25;
        s.voice.quiet_from = "23:30".into();
        s.behavior.performance = Performance::Saver;
        s.welcomed = true;
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert!(back.behavior.performance == Performance::Saver && back.welcomed);
        assert!(back.behavior.activity == Activity::Lively && back.hide_for_fullscreen && back.behavior.walk);
        assert!(back.voice.volume == 25 && back.voice.quiet_from == "23:30" && back.voice.quiet_to == "07:00");
    }
}
