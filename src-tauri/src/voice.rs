//! Voicelines: prerecorded clips from a character's `voicelines/` folder.
//!
//! `voicelines/voicelines.toml` maps triggers to clips. The page reports what happens ("click",
//! "pet", ...), and Rust picks a clip, decodes it, plays it and sends the page how loud each moment
//! is, for her mouth. Playing here, not in the webview, means every OS supports the same formats
//! and a greeting can play before anyone has clicked (webviews may block sound until then).
//! The sound device is only held open while she speaks.

use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use chrono::Timelike;
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{characters, settings};

/// What a clip can be played for. A time-of-day clip plays at startup or while she idles,
/// during that part of the day.
const TRIGGERS: [&str; 10] =
    ["start", "click", "pet", "pickup", "drop", "idle", "morning", "afternoon", "evening", "night"];
const FORMATS: [&str; 4] = ["ogg", "mp3", "wav", "flac"];
/// Largest clip file she will load, and where a longer clip is cut off (voicelines are short:
/// this keeps a strange file from filling the memory when it is decoded).
const MAX_CLIP_BYTES: u64 = 50 * 1024 * 1024;
const MAX_SECONDS: usize = 120;
/// Seconds between the values sent for her mouth.
const HOP: f32 = 0.03;
/// Silence after a clip before she may speak again, so reactions never pile up.
const GAP: Duration = Duration::from_millis(250);
/// A reaction that comes while she speaks (dropped during her pickup line) plays right after,
/// if it is still this recent by then.
const STILL_FRESH: Duration = Duration::from_millis(1500);
/// Quieter than this share of a clip's loudest moment counts as silence, at its start and end.
const SILENCE: f32 = 0.02;
/// Seconds of that silence kept at each end, so a clip does not start or stop abruptly.
const PAD: f32 = 0.03;

#[derive(Clone, Deserialize)]
struct Line {
    file: String,
    trigger: String,
    expression: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    line: Vec<Line>,
}

/// Sent to the page as "speaking" when a clip starts. An empty envelope means she stopped early.
#[derive(Clone, Serialize)]
struct Speaking {
    /// Loudness from 0 to 1 every `hop` seconds, relative to the clip's loudest moment.
    envelope: Vec<f32>,
    hop: f32,
    expression: Option<String>,
}

/// Whether a clip is playing (or just ended: see [`GAP`]).
static SPEAKING: AtomicBool = AtomicBool::new(false);
/// Which clip may keep playing: [`stop`] moves this on, which ends the current one.
static CLIP: AtomicU64 = AtomicU64::new(0);
/// Volume in percent, for the clip playing right now.
static VOLUME: AtomicU8 = AtomicU8::new(0);
/// The clip played last, so the same one does not play twice in a row.
static LAST: Mutex<Option<String>> = Mutex::new(None);
/// The latest reaction that came while she was speaking, and when.
static WAITING: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// Read a `voicelines/` folder: the usable lines, and what is wrong with the rest.
fn read(dir: &Path) -> (Vec<Line>, Vec<String>) {
    let Ok(text) = fs::read_to_string(dir.join("voicelines.toml")) else {
        let problem = dir.is_dir().then(|| "It has a voicelines folder but no voicelines.toml, so she will stay silent.".to_string());
        return (Vec::new(), problem.into_iter().collect());
    };
    let manifest: Manifest = match toml::from_str(&text) {
        Ok(manifest) => manifest,
        Err(_) => return (Vec::new(), vec!["Its voicelines.toml is damaged, so she will stay silent.".into()]),
    };
    let mut problems = Vec::new();
    let lines = manifest
        .line
        .into_iter()
        .filter(|line| {
            let problem = if !TRIGGERS.contains(&line.trigger.as_str()) {
                Some(format!("uses an unknown trigger, “{}”", line.trigger))
            } else if !is_clip_name(&line.file) {
                Some("is not a plain .ogg, .mp3, .wav or .flac file name".to_string())
            } else if fs::metadata(dir.join(&line.file)).map_or(true, |m| !m.is_file()) {
                Some("is missing".to_string())
            } else {
                None
            };
            if let Some(problem) = &problem {
                problems.push(format!("The voiceline “{}” {problem}, so it will not play.", line.file));
            }
            problem.is_none()
        })
        .collect();
    (lines, problems)
}

/// What is wrong with a `voicelines/` folder, in words for the person importing it.
pub fn check(dir: &Path) -> Vec<String> {
    read(dir).1
}

/// Whether a character has any voicelines she can play (the tray says so if not).
pub fn has_lines(app: &AppHandle, character: &str) -> bool {
    characters::voicelines_dir(app, character).is_some_and(|dir| !read(&dir).0.is_empty())
}

/// A plain audio file name, nothing that could point outside the `voicelines/` folder.
fn is_clip_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && Path::new(name)
            .extension()
            .is_some_and(|e| FORMATS.iter().any(|f| e.eq_ignore_ascii_case(f)))
}

/// The part of the day this hour (0 to 23) belongs to.
fn part_of_day(hour: u32) -> &'static str {
    match hour {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    }
}

/// Pick a line for this trigger, not the one played last unless it is the only one.
/// `roll` is any random number.
fn pick<'a>(lines: &'a [Line], trigger: &str, hour: u32, last: Option<&str>, roll: u64) -> Option<&'a Line> {
    let timely = trigger == "start" || trigger == "idle";
    let fits: Vec<&Line> = lines
        .iter()
        .filter(|l| l.trigger == trigger || (timely && l.trigger == part_of_day(hour)))
        .collect();
    let fresh: Vec<&Line> = fits.iter().copied().filter(|l| Some(l.file.as_str()) != last).collect();
    let from = if fresh.is_empty() { &fits } else { &fresh };
    (!from.is_empty()).then(|| from[(roll % from.len() as u64) as usize])
}

/// Minutes since midnight from "HH:MM".
fn minutes(time: &str) -> Option<u32> {
    let (hours, mins) = time.split_once(':')?;
    let (hours, mins): (u32, u32) = (hours.parse().ok()?, mins.parse().ok()?);
    (hours < 24 && mins < 60).then_some(hours * 60 + mins)
}

/// Whether this reads as a time, "HH:MM".
pub fn is_time(time: &str) -> bool {
    minutes(time).is_some()
}

/// Whether `now` (minutes since midnight) is inside the quiet hours, which may span midnight.
/// Times that cannot be read count as no quiet hours.
fn is_quiet(now: u32, from: &str, to: &str) -> bool {
    match (minutes(from), minutes(to)) {
        (Some(from), Some(to)) if from <= to => (from..to).contains(&now),
        (Some(from), Some(to)) => now >= from || now < to,
        _ => false,
    }
}

/// How loud each moment of a clip is: root mean square per [`HOP`], with the loudest moment as 1,
/// so a quietly recorded clip moves her mouth as much as a loud one.
fn envelope(samples: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let window = (rate as f32 * HOP) as usize * channels;
    let loudness: Vec<f32> = samples
        .chunks(window.max(1))
        .map(|chunk| (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt())
        .collect();
    let loudest = loudness.iter().copied().fold(0.0, f32::max);
    loudness.iter().map(|v| if loudest > 0.0 { v / loudest } else { 0.0 }).collect()
}

/// A clip without the silence at its start and end, so lines can follow each other closely.
fn trim(samples: &[f32], channels: usize, rate: u32) -> &[f32] {
    let loudest = samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
    let loud = |s: &f32| s.abs() > loudest * SILENCE;
    let (Some(first), Some(last)) = (samples.iter().position(loud), samples.iter().rposition(loud)) else {
        return samples;
    };
    let pad = (rate as f32 * PAD) as usize * channels;
    let start = first.saturating_sub(pad) / channels * channels;
    let end = ((last + pad) / channels + 1) * channels;
    &samples[start..end.min(samples.len())]
}

/// A clip's samples, its channel count and its sample rate.
fn decode(path: &Path) -> Result<(Vec<f32>, rodio::ChannelCount, rodio::SampleRate), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_CLIP_BYTES {
        return Err("the file is too large".into());
    }
    let decoder = Decoder::try_from(file).map_err(|e| e.to_string())?;
    let (channels, rate) = (decoder.channels(), decoder.sample_rate());
    let most = MAX_SECONDS * rate.get() as usize * channels.get() as usize;
    Ok((decoder.take(most).collect(), channels, rate))
}

/// A volume in percent as a loudness factor: ears hear volume on a curve, so 50% should sound
/// like about half as loud, not barely quieter.
fn gain() -> f32 {
    (VOLUME.load(Ordering::SeqCst).min(100) as f32 / 100.0).powi(2)
}

fn play(app: &AppHandle, path: &Path, expression: Option<String>, me: u64) -> Result<(), String> {
    let (samples, channels, rate) = decode(path)?;
    let samples = trim(&samples, channels.get() as usize, rate.get()).to_vec();
    let loudness = envelope(&samples, channels.get() as usize, rate.get());
    let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
    device.log_on_drop(false);
    let player = Player::connect_new(device.mixer());
    player.set_volume(gain());
    player.append(SamplesBuffer::new(channels, rate, samples));
    let _ = app.emit("speaking", Speaking { envelope: loudness, hop: HOP, expression });
    // Volume and stopping are checked as it plays, so the tray takes effect right away.
    while !player.empty() && CLIP.load(Ordering::SeqCst) == me {
        player.set_volume(gain());
        std::thread::sleep(Duration::from_millis(30));
    }
    if CLIP.load(Ordering::SeqCst) == me {
        std::thread::sleep(Duration::from_millis(100)); // the device still holds the last moments
    } else {
        let _ = app.emit("speaking", Speaking { envelope: Vec::new(), hop: HOP, expression: None });
    }
    Ok(())
}

/// Something happened: play a line for it, unless she is muted, it is quiet hours, or her
/// character has no line for it. While she speaks, a reaction waits its turn (see [`STILL_FRESH`]).
pub fn say(app: &AppHandle, trigger: &str) {
    if SPEAKING.load(Ordering::SeqCst) {
        if trigger != "idle" && trigger != "start" {
            *WAITING.lock().unwrap() = Some((trigger.to_string(), Instant::now()));
        }
        return;
    }
    let saved = settings::load(app).voice;
    let now = chrono::Local::now();
    let quiet = saved.quiet_hours && is_quiet(now.hour() * 60 + now.minute(), &saved.quiet_from, &saved.quiet_to);
    if saved.mute || quiet {
        return;
    }
    let Some(dir) = characters::voicelines_dir(app, &characters::selected(app)) else { return };
    let lines = read(&dir).0;
    let roll = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let mut last = LAST.lock().unwrap();
    let Some(line) = pick(&lines, trigger, now.hour(), last.as_deref(), roll) else { return };
    if SPEAKING.swap(true, Ordering::SeqCst) {
        return;
    }
    *last = Some(line.file.clone());
    VOLUME.store(saved.volume, Ordering::SeqCst);

    let path: PathBuf = dir.join(&line.file);
    let expression = line.expression.clone();
    let me = CLIP.load(Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        // A clip that cannot play, or a computer with no sound device, just means silence.
        if let Err(e) = play(&app, &path, expression, me) {
            eprintln!("Could not play {}: {e}", path.display());
        }
        std::thread::sleep(GAP);
        SPEAKING.store(false, Ordering::SeqCst);
        let waiting = WAITING.lock().unwrap().take();
        if let Some((trigger, _)) = waiting.filter(|(_, at)| at.elapsed() < STILL_FRESH) {
            say(&app, &trigger);
        }
    });
}

/// Tray → Voice changed: the clip playing right now follows it.
pub fn apply(saved: &settings::Voice) {
    VOLUME.store(saved.volume, Ordering::SeqCst);
    if saved.mute {
        stop();
    }
}

/// End the clip playing, if any (she was hidden, muted or replaced).
pub fn stop() {
    *WAITING.lock().unwrap() = None;
    CLIP.fetch_add(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(file: &str, trigger: &str) -> Line {
        Line { file: file.into(), trigger: trigger.into(), expression: None }
    }

    /// A fresh `voicelines/` folder holding these files and this manifest.
    fn folder(name: &str, files: &[&str], manifest: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("openmate-test-voice-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for file in files {
            fs::write(dir.join(file), b"audio").unwrap();
        }
        if let Some(manifest) = manifest {
            fs::write(dir.join("voicelines.toml"), manifest).unwrap();
        }
        dir
    }

    #[test]
    fn reads_a_manifest_and_reports_what_it_cannot_use() {
        let dir = folder(
            "manifest",
            &["hi.ogg", "purr.MP3"],
            Some(
                r#"
                [[line]]
                file = "hi.ogg"
                trigger = "start"
                expression = "happy"
                [[line]]
                file = "purr.MP3"
                trigger = "pet"
                [[line]]
                file = "gone.ogg"
                trigger = "click"
                [[line]]
                file = "hi.ogg"
                trigger = "dance"
                [[line]]
                file = "../hi.ogg"
                trigger = "click"
                "#,
            ),
        );
        let (lines, problems) = read(&dir);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].expression.as_deref(), Some("happy"));
        assert_eq!(lines[1].expression, None);
        assert!(problems[0].contains("gone.ogg") && problems[0].contains("missing"), "{problems:?}");
        assert!(problems[1].contains("“dance”"), "{problems:?}");
        assert!(problems[2].contains("plain"), "{problems:?}");
    }

    #[test]
    fn a_missing_or_damaged_manifest_is_only_a_problem_if_voicelines_exist() {
        assert!(check(&std::env::temp_dir().join("openmate-test-voice-no-such-folder")).is_empty());
        assert!(check(&folder("none", &["hi.ogg"], None))[0].contains("no voicelines.toml"));
        assert!(check(&folder("damaged", &[], Some("[[line]")))[0].contains("damaged"));
    }

    #[test]
    fn only_plain_audio_file_names_are_clips() {
        for good in ["hi.ogg", "Good Morning.MP3", "a.wav", "b.flac"] {
            assert!(is_clip_name(good), "{good}");
        }
        for bad in ["../hi.ogg", "sub\\hi.ogg", "C:hi.ogg", ".hi.ogg", "hi.opus", "hi"] {
            assert!(!is_clip_name(bad), "{bad}");
        }
    }

    #[test]
    fn time_of_day_lines_join_the_greeting_and_idle_talk_only() {
        let lines = [line("hi", "start"), line("sun", "morning"), line("moon", "night")];
        let picked = |trigger, hour, roll| pick(&lines, trigger, hour, None, roll).map(|l| l.file.as_str());
        assert_eq!(picked("start", 8, 0), Some("hi"));
        assert_eq!(picked("start", 8, 1), Some("sun"));
        assert_eq!(picked("start", 23, 1), Some("moon"));
        assert_eq!(picked("idle", 3, 0), Some("moon"));
        assert_eq!(picked("idle", 14, 0), None);
        assert_eq!(picked("click", 8, 0), None);
    }

    #[test]
    fn does_not_repeat_the_last_line_unless_it_is_the_only_one() {
        let lines = [line("a", "click"), line("b", "click")];
        assert_eq!(pick(&lines, "click", 8, Some("a"), 0).unwrap().file, "b");
        assert_eq!(pick(&lines[..1], "click", 8, Some("a"), 0).unwrap().file, "a");
    }

    #[test]
    fn quiet_hours_can_span_midnight() {
        let at = |h: u32, m: u32| h * 60 + m;
        assert!(is_quiet(at(23, 0), "22:00", "07:00"));
        assert!(is_quiet(at(6, 59), "22:00", "07:00"));
        assert!(!is_quiet(at(7, 0), "22:00", "07:00"));
        assert!(!is_quiet(at(12, 0), "22:00", "07:00"));
        assert!(is_quiet(at(13, 0), "12:30", "14:00"));
        assert!(!is_quiet(at(15, 0), "12:30", "14:00"));
        assert!(!is_quiet(at(23, 0), "soon", "07:00"));
        assert!(!is_quiet(at(23, 0), "25:00", "07:00"));
    }

    #[test]
    fn the_envelope_follows_loudness_relative_to_the_loudest_moment() {
        // 0.03 s of stereo at 1000 Hz is 60 samples per value: quiet, loud, silent.
        let mut samples = vec![0.05f32; 60];
        samples.extend(vec![0.2f32; 60]);
        samples.extend(vec![0.0f32; 60]);
        let values = envelope(&samples, 2, 1000);
        assert_eq!(values.len(), 3);
        assert!((values[0] - 0.25).abs() < 0.001 && values[1] == 1.0 && values[2] == 0.0, "{values:?}");
        assert_eq!(envelope(&[0.0; 120], 2, 1000), vec![0.0, 0.0]);
    }

    #[test]
    fn silence_at_the_ends_is_trimmed_to_a_short_pad() {
        // Stereo at 1000 Hz: 30 ms of padding is 30 frames, 60 samples.
        let mut samples = vec![0.001f32; 400]; // 200 ms of near silence
        samples.extend(vec![0.5f32; 100]);
        samples.extend(vec![0.0f32; 1000]); // 500 ms of silence
        let kept = trim(&samples, 2, 1000);
        assert_eq!(kept.len(), 60 + 100 + 60);
        assert_eq!(kept[60], 0.5);
        assert_eq!(trim(&[0.0; 10], 2, 1000).len(), 10);
    }

    #[test]
    fn decodes_a_wav_and_refuses_what_is_not_audio() {
        let dir = folder("decode", &["not-audio.wav"], None);
        assert!(decode(&dir.join("not-audio.wav")).is_err());

        // A minimal 16-bit mono WAV: 100 samples at 8000 Hz.
        let data: Vec<u8> = (0..100).flat_map(|_| 8192i16.to_le_bytes()).collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(&data);
        let path = dir.join("tone.wav");
        fs::write(&path, wav).unwrap();
        let (samples, channels, rate) = decode(&path).unwrap();
        assert_eq!((samples.len(), channels.get(), rate.get()), (100, 1, 8000));
        assert!((samples[0] - 0.25).abs() < 0.001, "{}", samples[0]);
    }
}
