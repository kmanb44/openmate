mod characters;
mod ledges;
mod settings;
mod voice;
#[cfg(target_os = "linux")]
mod x11;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tauri::ipc::Response;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

/// Where the cursor is relative to the window's top-left corner, in CSS pixels,
/// anywhere on the screen (outside the window too, so she can look at it).
/// The page needs this from Rust because a click-through window gets no mouse events.
/// An error means the cursor cannot be read at all (Wayland does not allow it),
/// so the page keeps her clickable instead of guessing.
#[tauri::command]
fn cursor_position(window: WebviewWindow) -> Result<(f64, f64), String> {
    let cursor = window.cursor_position().map_err(|e| e.to_string())?;
    let origin = window.inner_position().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    Ok(((cursor.x - origin.x as f64) / scale, (cursor.y - origin.y as f64) / scale))
}

/// Width / height of her window (360 x 560 at the default size).
const ASPECT: f64 = 360.0 / 560.0;
/// Smallest window height, in logical pixels.
const MIN_HEIGHT: f64 = 200.0;

/// Make her bigger or smaller by resizing the whole window, so she is never cropped.
/// Her feet stay where they are: the window grows up and out from its bottom centre.
#[tauri::command]
fn resize_by(window: WebviewWindow, factor: f64) -> tauri::Result<()> {
    let size = window.inner_size()?;
    let pos = window.outer_position()?;
    let scale = window.scale_factor()?;
    // Grow no taller than the room between her feet and the top of the screen.
    let feet_y = pos.y as f64 + size.height as f64;
    let max_height = window
        .current_monitor()?
        .map_or(1600.0 * scale, |m| feet_y - m.position().y as f64)
        .max(MIN_HEIGHT * scale);
    let height = (size.height as f64 * factor).clamp(MIN_HEIGHT * scale, max_height);
    let width = height * ASPECT;
    let x = pos.x as f64 + (size.width as f64 - width) / 2.0;
    let y = pos.y as f64 + (size.height as f64 - height);
    window.set_size(PhysicalSize::new(width.round() as u32, height.round() as u32))?;
    window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
}

/// One step of walking: move her window sideways by `dx` physical pixels, staying inside
/// her monitor's work area (above the taskbar / Dock). Returns false once she reaches an edge.
#[tauri::command]
fn walk_by(window: WebviewWindow, dx: i32) -> tauri::Result<bool> {
    let pos = window.outer_position()?;
    let width = window.outer_size()?.width as i32;
    let Some(monitor) = window.current_monitor()? else { return Ok(false) };
    let area = monitor.work_area();
    let min = area.position.x;
    let max = (area.position.x + area.size.width as i32 - width).max(min);
    let x = (pos.x + dx).clamp(min, max);
    window.set_position(PhysicalPosition::new(x, pos.y))?;
    Ok(x == pos.x + dx)
}

/// Other apps' windows and the edges she could sit on, plus her monitor's work area.
#[tauri::command]
fn surroundings(window: WebviewWindow) -> tauri::Result<ledges::Surroundings> {
    ledges::surroundings(&window)
}

/// Which follower may run: starting a new one or calling `unfollow` stops the old one.
static FOLLOWER: AtomicU64 = AtomicU64::new(0);

/// How often she checks the window she sits on, in milliseconds (tray → Performance).
static FOLLOW_MS: AtomicU64 = AtomicU64::new(8);

/// How often she checks that no other window has come in front of the edge under her
/// (this lists every window, so it runs far less often than following).
const COVER_CHECK_EVERY: std::time::Duration = std::time::Duration::from_millis(100);
/// How long the edge must stay covered before she falls: Alt-Tab's overlay and the like pass quickly.
const COVERED_FOR: std::time::Duration = std::time::Duration::from_millis(300);

/// While she sits on window `id`, keep her window at `(dx, dy)` from that window's top-left
/// corner, checking every few milliseconds so she moves smoothly with it. When the window closes,
/// is minimized, would push her above `ceiling` (maximized), or another window covers the edge
/// under her, sends "perch-lost" and stops.
#[tauri::command]
fn follow(window: WebviewWindow, id: u64, dx: i32, dy: i32, ceiling: i32) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    let half_width = window.outer_size()?.width as i32 / 2;
    let me = FOLLOWER.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut last = None;
        let mut last_check = std::time::Instant::now();
        let mut covered_since = None;
        while FOLLOWER.load(Ordering::SeqCst) == me {
            let lost = match ledges::rect(id, scale) {
                Some(r) if r.top + dy >= ceiling => {
                    let pos = (r.left + dx, r.top + dy);
                    if last != Some(pos) {
                        last = Some(pos);
                        ledges::move_window(&window, pos.0, pos.1);
                    }
                    if last_check.elapsed() >= COVER_CHECK_EVERY {
                        last_check = std::time::Instant::now();
                        if ledges::edge_visible_at(&window, id, pos.0 + half_width) {
                            covered_since = None;
                        } else {
                            covered_since.get_or_insert(last_check);
                        }
                    }
                    covered_since.is_some_and(|since: std::time::Instant| since.elapsed() >= COVERED_FOR)
                }
                _ => true,
            };
            if lost {
                if FOLLOWER.load(Ordering::SeqCst) == me {
                    let _ = window.emit("perch-lost", ());
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(FOLLOW_MS.load(Ordering::SeqCst)));
        }
    });
    Ok(())
}

/// Whether the main mouse button is down. Async so it runs off the main thread, which an OS
/// window drag keeps busy.
#[tauri::command]
async fn primary_button_down() -> Option<bool> {
    ledges::primary_button_down()
}

/// She stopped sitting: stop following the window under her.
#[tauri::command]
fn unfollow() {
    FOLLOWER.fetch_add(1, Ordering::SeqCst);
}

/// Put her window's top-left corner here, in physical pixels (sitting, falling).
#[tauri::command]
fn move_to(window: WebviewWindow, x: i32, y: i32) -> tauri::Result<()> {
    window.set_position(PhysicalPosition::new(x, y))
}

/// How she behaves (tray → Behavior). Sent again as a "behavior" event when it changes.
#[tauri::command]
fn behavior(app: AppHandle) -> settings::Behavior {
    settings::load(&app).behavior
}

/// Save a change to the tray's Behavior choices and tell the page.
fn change_behavior(app: &AppHandle, change: impl FnOnce(&mut settings::Settings)) {
    match settings::update(app, change) {
        Ok(saved) => {
            FOLLOW_MS.store(saved.behavior.performance.follow_ms(), Ordering::SeqCst);
            let _ = app.emit("behavior", saved.behavior);
        }
        Err(e) => show_error(app, "Could not save this setting", &e),
    }
    refresh_menu(app);
}

/// Something happened that she might say something about. She stays silent while hidden.
#[tauri::command]
fn voice_trigger(app: AppHandle, window: WebviewWindow, trigger: String) {
    if window.is_visible().unwrap_or(false) {
        voice::say(&app, &trigger);
    }
}

/// Save a change to the tray's Voice choices; a clip playing right now follows it.
fn change_voice(app: &AppHandle, change: impl FnOnce(&mut settings::Voice)) {
    match settings::update(app, |s| change(&mut s.voice)) {
        Ok(saved) => voice::apply(&saved.voice),
        Err(e) => show_error(app, "Could not save this setting", &e),
    }
    refresh_menu(app);
}

/// Put her at the bottom centre of monitor `index` (tray → Move to).
fn move_to_monitor(app: &AppHandle, index: usize) {
    let Some(window) = app.get_webview_window("main") else { return };
    let (Ok(monitors), Ok(size)) = (window.available_monitors(), window.outer_size()) else { return };
    let Some(monitor) = monitors.get(index) else { return };
    let area = monitor.work_area();
    unfollow(); // she stops sitting on whatever window she was on
    let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
    let y = area.position.y + area.size.height as i32 - size.height as i32;
    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.show();
    let _ = app.emit("placed", ());
}

/// The tray's size presets, as a share of the screen's height.
const SIZES: [u32; 4] = [25, 50, 75, 100];

/// Which size preset she is at now, if any: scrolling can leave her anywhere in between.
fn size_preset(window: &WebviewWindow) -> Option<u32> {
    let height = window.inner_size().ok()?.height as f64;
    let screen = window.current_monitor().ok()??.work_area().size.height as f64;
    SIZES.into_iter().find(|&percent| (height / screen * 100.0 - percent as f64).abs() < 1.0)
}

/// Tray → Size: make her this share of the screen's height, growing up and out from the window's
/// bottom centre like scrolling does, but always reaching the size: near the top of the screen she
/// grows downward instead. The page then settles her on whatever is under her.
fn set_size(app: &AppHandle, percent: u32) {
    let Some(window) = app.get_webview_window("main") else { return };
    let (Ok(size), Ok(pos), Ok(Some(monitor))) = (window.inner_size(), window.outer_position(), window.current_monitor()) else { return };
    let area = monitor.work_area();
    let height = area.size.height as f64 * percent as f64 / 100.0;
    let width = height * ASPECT;
    let x = pos.x as f64 + (size.width as f64 - width) / 2.0;
    let y = (pos.y as f64 + size.height as f64 - height).max(area.position.y as f64);
    let _ = app.emit("placed", ());
    let _ = window.set_size(PhysicalSize::new(width.round() as u32, height.round() as u32));
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    refresh_menu(app);
}

/// Open the settings file in a text editor, creating it first if nothing has been saved yet.
/// `.toml` often has no app assigned to it, so ask for the system's plain text editor.
fn edit_settings(app: &AppHandle) {
    let failed = "Could not open the settings file";
    let path = match settings::file(app) {
        Ok(path) => path,
        Err(e) => return show_error(app, failed, &e),
    };
    if !path.exists() {
        if let Err(e) = settings::save(app, &settings::load(app)) {
            return show_error(app, failed, &e);
        }
    }
    let editor = if cfg!(windows) {
        Some("notepad")
    } else if cfg!(target_os = "macos") {
        Some("TextEdit")
    } else {
        None
    };
    if app.opener().open_path(path.to_string_lossy(), editor).is_err() {
        // No such editor: at least show the file, so it can be opened by hand.
        if let Err(e) = app.opener().reveal_item_in_dir(&path) {
            show_error(app, failed, &e.to_string());
        }
    }
}

/// Once a second: keep the tray true to what changed outside it, and speak up if the settings
/// file was edited into something unusable.
fn watch_outside_changes(app: AppHandle) {
    std::thread::spawn(move || {
        let mut menu_shows = None;
        let mut reported = None;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let saved = settings::load(&app);
            let size = app.get_webview_window("main").and_then(|w| size_preset(&w));
            let now = (saved.voice.quiet_from, saved.voice.quiet_to, size);
            if menu_shows.is_some() && menu_shows.as_ref() != Some(&now) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || refresh_menu(&handle));
            }
            menu_shows = Some(now);

            let text = settings::file(&app).ok().and_then(|path| std::fs::read_to_string(path).ok());
            let problem = text.and_then(|text| settings::problem(&text));
            if let Some(problem) = problem.as_ref().filter(|p| reported.as_ref() != Some(*p)) {
                show_error(&app, "There is a mistake in settings.toml", problem);
            }
            reported = problem;
        }
    });
}

/// Open the welcome / help window, or bring it forward if it is already open.
fn show_help(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("help") {
        let _ = window.set_focus();
        return;
    }
    let opened = WebviewWindowBuilder::new(app, "help", WebviewUrl::App("help.html".into()))
        .title("Welcome to OpenMate")
        .inner_size(460.0, 640.0)
        .resizable(false)
        .maximizable(false)
        .build();
    match opened {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(e) => show_error(app, "Could not open help", &e.to_string()),
    }
}

/// Whether she is hidden because a full-screen app is in front (not because you hid her).
static HIDDEN_FOR_FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// Once a second: hide her while a full-screen app is in front, if that is switched on,
/// and show her again when it is gone. Windows and macOS; elsewhere nothing is detected.
fn watch_fullscreen(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let Some(window) = app.get_webview_window("main") else { continue };
        let wanted = settings::load(&app).hide_for_fullscreen;
        let monitors: Vec<ledges::Rect> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| ledges::Rect {
                left: m.position().x,
                top: m.position().y,
                right: m.position().x + m.size().width as i32,
                bottom: m.position().y + m.size().height as i32,
            })
            .collect();
        let full = wanted && ledges::front_window(&window).is_some_and(|w| ledges::covers_a_monitor(w, &monitors));
        if full && !HIDDEN_FOR_FULLSCREEN.load(Ordering::SeqCst) {
            if window.is_visible().unwrap_or(false) {
                HIDDEN_FOR_FULLSCREEN.store(true, Ordering::SeqCst);
                voice::stop();
                let _ = window.hide();
            }
        } else if !full && HIDDEN_FOR_FULLSCREEN.swap(false, Ordering::SeqCst) {
            let _ = window.show();
        }
    });
}

/// The chosen character's model file. Empty for the built-in character:
/// the page then loads the model bundled with the app.
#[tauri::command]
async fn character_model(app: AppHandle) -> Result<Response, String> {
    match characters::model_path(&app, &characters::selected(&app)) {
        None => Ok(Response::new(Vec::new())),
        Some(path) => std::fs::read(path).map(Response::new).map_err(|e| e.to_string()),
    }
}

/// The chosen character's animation clips (`animations/*.vrma` in her folder), by file name.
#[tauri::command]
fn character_animations(app: AppHandle) -> Vec<String> {
    characters::animations(&app, &characters::selected(&app))
}

/// One clip listed by `character_animations`.
#[tauri::command]
async fn character_animation(app: AppHandle, name: String) -> Result<Response, String> {
    let path = characters::animation_path(&app, &characters::selected(&app), &name)
        .ok_or_else(|| format!("No animation called {name}"))?;
    std::fs::read(path).map(Response::new).map_err(|e| e.to_string())
}

/// The tray / menu-bar menu. Rebuilt whenever what it shows changes.
fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let current = characters::selected(app);
    let character_menu = Submenu::with_id(app, "characters", "Character", true)?;
    for c in characters::list(app) {
        let id = format!("character:{}", c.id);
        character_menu.append(&CheckMenuItem::with_id(app, id, &c.name, true, c.id == current, None::<&str>)?)?;
    }
    character_menu.append(&PredefinedMenuItem::separator(app)?)?;
    character_menu.append(&MenuItem::with_id(app, "import", "Import a .vrm or pack…", true, None::<&str>)?)?;
    let removable = current != characters::BUILT_IN;
    let current_name = characters::list(app).into_iter().find(|c| c.id == current).map(|c| c.name);
    let remove_label = match (&current_name, removable) {
        (Some(name), true) => format!("Remove “{name}”…"),
        _ => "Remove…".into(),
    };
    character_menu.append(&MenuItem::with_id(app, "remove", remove_label, removable, None::<&str>)?)?;
    character_menu.append(&MenuItem::with_id(app, "open_folder", "Open characters folder", true, None::<&str>)?)?;

    let saved = settings::load(app);
    let b = &saved.behavior;
    let behavior_menu = Submenu::with_id(app, "behavior", "Behavior", true)?;
    behavior_menu.append(&CheckMenuItem::with_id(app, "walk", "Walk and climb around", true, b.walk, None::<&str>)?)?;
    behavior_menu.append(&CheckMenuItem::with_id(app, "gravity", "Fall when dropped", true, b.gravity, None::<&str>)?)?;
    behavior_menu.append(&PredefinedMenuItem::separator(app)?)?;
    use settings::Activity;
    for (id, label, level) in [
        ("activity:calm", "Calm", Activity::Calm),
        ("activity:normal", "Normal", Activity::Normal),
        ("activity:lively", "Lively", Activity::Lively),
    ] {
        behavior_menu.append(&CheckMenuItem::with_id(app, id, label, true, b.activity == level, None::<&str>)?)?;
    }
    behavior_menu.append(&PredefinedMenuItem::separator(app)?)?;
    behavior_menu.append(&CheckMenuItem::with_id(
        app,
        "hide_for_fullscreen",
        "Hide during full-screen apps",
        true,
        saved.hide_for_fullscreen,
        None::<&str>,
    )?)?;
    let v = &saved.voice;
    let voice_menu = Submenu::with_id(app, "voice", "Voice", true)?;
    if !voice::has_lines(app, &current) {
        voice_menu.append(&MenuItem::with_id(app, "no_voicelines", "This character has no voicelines", false, None::<&str>)?)?;
        voice_menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    voice_menu.append(&CheckMenuItem::with_id(app, "mute", "Mute", true, v.mute, None::<&str>)?)?;
    voice_menu.append(&PredefinedMenuItem::separator(app)?)?;
    for percent in [25, 50, 75, 100] {
        let id = format!("volume:{percent}");
        voice_menu.append(&CheckMenuItem::with_id(app, id, format!("{percent}%"), true, v.volume == percent, None::<&str>)?)?;
    }
    voice_menu.append(&PredefinedMenuItem::separator(app)?)?;
    let quiet = format!("Quiet hours ({}–{})", v.quiet_from, v.quiet_to);
    voice_menu.append(&CheckMenuItem::with_id(app, "quiet_hours", quiet, true, v.quiet_hours, None::<&str>)?)?;
    voice_menu.append(&MenuItem::with_id(app, "edit_quiet_times", "Edit quiet times…", true, None::<&str>)?)?;

    let window = app.get_webview_window("main");
    let current_size = window.as_ref().and_then(size_preset);
    let size_menu = Submenu::with_id(app, "size", "Size", true)?;
    for percent in SIZES {
        let id = format!("size:{percent}");
        size_menu.append(&CheckMenuItem::with_id(app, id, format!("{percent}%"), true, current_size == Some(percent), None::<&str>)?)?;
    }

    use settings::Performance;
    let performance_menu = Submenu::with_id(app, "performance", "Performance", true)?;
    for (id, label, level) in [
        ("performance:saver", "Battery saver (30 fps)", Performance::Saver),
        ("performance:balanced", "Balanced (60 fps)", Performance::Balanced),
        ("performance:smoothest", "Smoothest (no limit)", Performance::Smoothest),
    ] {
        performance_menu.append(&CheckMenuItem::with_id(app, id, label, true, b.performance == level, None::<&str>)?)?;
    }

    let monitor_menu = Submenu::with_id(app, "monitors", "Move to", true)?;
    let monitors = app.get_webview_window("main").and_then(|w| w.available_monitors().ok()).unwrap_or_default();
    for (i, m) in monitors.iter().enumerate() {
        let label = format!("Screen {} ({} × {})", i + 1, m.size().width, m.size().height);
        monitor_menu.append(&MenuItem::with_id(app, format!("monitor:{i}"), label, true, None::<&str>)?)?;
    }

    let at_login = app.autolaunch().is_enabled().unwrap_or(false);
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", "Show / hide", true, None::<&str>)?,
            &character_menu,
            &size_menu,
            &behavior_menu,
            &voice_menu,
            &performance_menu,
            &monitor_menu,
            &CheckMenuItem::with_id(app, "at_login", "Start at login", true, at_login, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "help", "Help", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "Quit OpenMate", true, None::<&str>)?,
        ],
    )
}

fn refresh_menu(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "toggle" => {
            if let Some(window) = app.get_webview_window("main") {
                HIDDEN_FOR_FULLSCREEN.store(false, Ordering::SeqCst); // your choice wins
                if window.is_visible().unwrap_or(false) {
                    voice::stop();
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                }
            }
        }
        "at_login" => {
            let autostart = app.autolaunch();
            let _ = if autostart.is_enabled().unwrap_or(false) {
                autostart.disable()
            } else {
                autostart.enable()
            };
            refresh_menu(app); // shows the real state, even if the change failed
        }
        "walk" => change_behavior(app, |s| s.behavior.walk = !s.behavior.walk),
        "gravity" => change_behavior(app, |s| s.behavior.gravity = !s.behavior.gravity),
        "activity:calm" => change_behavior(app, |s| s.behavior.activity = settings::Activity::Calm),
        "activity:normal" => change_behavior(app, |s| s.behavior.activity = settings::Activity::Normal),
        "activity:lively" => change_behavior(app, |s| s.behavior.activity = settings::Activity::Lively),
        "hide_for_fullscreen" => change_behavior(app, |s| s.hide_for_fullscreen = !s.hide_for_fullscreen),
        "mute" => change_voice(app, |v| v.mute = !v.mute),
        "quiet_hours" => change_voice(app, |v| v.quiet_hours = !v.quiet_hours),
        "edit_quiet_times" => edit_settings(app),
        "performance:saver" => change_behavior(app, |s| s.behavior.performance = settings::Performance::Saver),
        "performance:balanced" => change_behavior(app, |s| s.behavior.performance = settings::Performance::Balanced),
        "performance:smoothest" => change_behavior(app, |s| s.behavior.performance = settings::Performance::Smoothest),
        "help" => show_help(app),
        "import" => pick_and_import(app),
        "remove" => confirm_remove(app),
        "open_folder" => {
            if let Ok(dir) = characters::folder(app) {
                let _ = std::fs::create_dir_all(&dir);
                let _ = app.opener().open_path(dir.to_string_lossy(), None::<&str>);
            }
        }
        "quit" => app.exit(0),
        other => {
            if let Some(character) = other.strip_prefix("character:") {
                switch_to(app, character);
            } else if let Some(index) = other.strip_prefix("monitor:").and_then(|i| i.parse().ok()) {
                move_to_monitor(app, index);
            } else if let Some(percent) = other.strip_prefix("volume:").and_then(|p| p.parse().ok()) {
                change_voice(app, |v| v.volume = percent);
            } else if let Some(percent) = other.strip_prefix("size:").and_then(|p| p.parse().ok()) {
                set_size(app, percent);
            }
        }
    }
}

/// Show another character: save the choice and reload the page, which then loads her.
fn switch_to(app: &AppHandle, id: &str) {
    voice::stop();
    if let Err(e) = characters::select(app, id) {
        show_error(app, "Could not switch character", &e);
    }
    refresh_menu(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.reload();
    }
}

fn show_error(app: &AppHandle, title: &str, message: &str) {
    app.dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

/// Ask, then move the current character to the Trash / Recycle Bin and show the default one.
fn confirm_remove(app: &AppHandle) {
    let id = characters::selected(app);
    let Some(character) = characters::list(app).into_iter().find(|c| c.id == id && c.id != characters::BUILT_IN)
    else {
        return;
    };
    let message = format!(
        "Remove “{}” from OpenMate?\n\nHer folder moves to the Trash (Recycle Bin on Windows). \
         The file you imported her from is not touched.",
        character.name
    );
    let handle = app.clone();
    app.dialog()
        .message(message)
        .title("Remove character")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Remove".into(), "Cancel".into()))
        .show(move |remove| {
            if !remove {
                return;
            }
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || match characters::remove(&app, &character.id) {
                Ok(()) => switch_to(&app, characters::BUILT_IN),
                Err(e) => show_error(&app, "Could not remove this character", &e),
            });
        });
}

fn pick_and_import(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Choose a VRM model or character pack")
        .add_filter("VRM model or character pack", &["vrm", "zip"])
        .pick_file(move |file| {
            if let Some(path) = file.and_then(|f| f.into_path().ok()) {
                import(&handle, path);
            }
        });
}

/// Copy or unpack a model, show its usage terms, and add it as a character if the user agrees.
/// Runs off the main thread: copying a large model would freeze her.
fn import(app: &AppHandle, path: PathBuf) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let failed = "Could not import this model";
        let root = match characters::folder(&app) {
            Ok(root) => root,
            Err(e) => return show_error(&app, failed, &e),
        };
        let staged = match characters::stage(&root, &path) {
            Ok(staged) => staged,
            Err(e) => return show_error(&app, failed, &e),
        };
        match characters::inspect(&staged.model()) {
            Ok(mut info) => {
                info.warnings.extend(voice::check(&staged.voicelines()));
                ask_to_import(&app, root, staged, info)
            }
            Err(e) => {
                characters::discard(staged);
                show_error(&app, failed, &e);
            }
        }
    });
}

fn ask_to_import(app: &AppHandle, root: PathBuf, staged: characters::Staged, info: characters::VrmInfo) {
    let name = staged.pack_name.clone().unwrap_or(info.name);
    let mut text = format!("{name} (VRM {})\n\nUsage terms set by the model's author:\n", info.version);
    if info.license.is_empty() {
        text += "• none given\n";
    }
    for term in &info.license {
        text += &format!("• {term}\n");
    }
    if !info.warnings.is_empty() {
        text += "\nGood to know:\n";
        for warning in &info.warnings {
            text += &format!("• {warning}\n");
        }
    }
    text += "\nOnly import models you are allowed to use.";

    let handle = app.clone();
    app.dialog()
        .message(text)
        .title("Import character")
        .buttons(MessageDialogButtons::OkCancelCustom("Import".into(), "Cancel".into()))
        .show(move |import| {
            if !import {
                return characters::discard(staged);
            }
            // Menus and windows are changed on the main thread.
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || match characters::commit(&root, staged, &name) {
                Ok(id) => switch_to(&app, &id),
                Err(e) => show_error(&app, "Could not import this model", &e),
            });
        });
}

#[cfg(target_os = "macos")]
tauri_nspanel::tauri_panel! {
    panel!(MatePanel {
        config: {
            can_become_key_window: true,
            is_floating_panel: true
        }
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    builder
        // Remember where she was left and how big she was, and restore both next launch.
        // A saved position on a monitor that is no longer connected is ignored.
        // (New file name: older versions saved no size, which would restore as 0 x 0.)
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_filename("window-state.json")
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .with_denylist(&["help"])
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![cursor_position, resize_by, character_model, character_animations, character_animation, behavior, voice_trigger, primary_button_down, walk_by, surroundings, move_to, follow, unfollow])
        // Drop a .vrm file or a .zip character pack onto her to import it.
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let importable = |p: &&PathBuf| {
                    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vrm") || e.eq_ignore_ascii_case("zip"))
                };
                match paths.iter().find(importable) {
                    Some(path) => import(window.app_handle(), path.clone()),
                    None => show_error(
                        window.app_handle(),
                        "Could not import this file",
                        "Drop a .vrm model or a .zip character pack onto her to import it.",
                    ),
                }
            }
        })
        .setup(|app| {
            #[cfg(windows)]
            ledges::clear_dead_tray_icons();
            TrayIconBuilder::with_id("main")
                .icon(tauri::include_image!("icons/tray.png")) // her face bigger than in the app icon, to read at 16 px
                .tooltip("OpenMate")
                .menu(&build_menu(app.handle())?)
                .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
                .build(app)?;
            watch_fullscreen(app.handle().clone());
            watch_outside_changes(app.handle().clone());
            let saved = settings::load(app.handle());
            FOLLOW_MS.store(saved.behavior.performance.follow_ms(), Ordering::SeqCst);
            // The first time she appears, say how things work (once; then it is under tray → Help).
            // A typo in the file makes it read as "never welcomed": leave that file alone to be fixed.
            if !saved.welcomed && !settings::damaged(app.handle()) {
                show_help(app.handle());
                let _ = settings::update(app.handle(), |s| s.welcomed = true);
            }

            #[cfg(target_os = "macos")]
            {
                use tauri_nspanel::{CollectionBehavior, PanelLevel, StyleMask, WebviewWindowExt};
                // No Dock icon: she lives in the menu bar.
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                // A plain window cannot show over another app's full-screen Space;
                // a non-activating panel can. So her window becomes one.
                let panel = app.get_webview_window("main").unwrap().to_panel::<MatePanel>()?;
                panel.set_level(PanelLevel::Floating.value());
                panel
                    .add_style_mask(StyleMask::empty().nonactivating_panel().value())
                    .expect("macOS refused the non-activating panel style");
                panel.set_collection_behavior(
                    CollectionBehavior::new()
                        .can_join_all_spaces()
                        .full_screen_auxiliary()
                        .stationary()
                        .value(),
                );
                panel.set_hides_on_deactivate(false);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
