mod characters;
mod ledges;
mod settings;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::ipc::Response;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent,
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

/// How often she checks the window she sits on. macOS reports window moves less evenly,
/// so it is checked twice as often there (still under 2% of one core on an M3 Air).
const FOLLOW_EVERY: std::time::Duration =
    std::time::Duration::from_millis(if cfg!(target_os = "macos") { 4 } else { 8 });

/// While she sits on window `id`, keep her window at `(dx, dy)` from that window's top-left
/// corner, checking every few milliseconds so she moves smoothly with it. When the window closes,
/// is minimized, or would push her above `ceiling` (maximized), sends "perch-lost" and stops.
#[tauri::command]
fn follow(window: WebviewWindow, id: u64, dx: i32, dy: i32, ceiling: i32) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    let me = FOLLOWER.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut last = None;
        while FOLLOWER.load(Ordering::SeqCst) == me {
            match ledges::rect(id, scale) {
                Some(r) if r.top + dy >= ceiling => {
                    let pos = (r.left + dx, r.top + dy);
                    if last != Some(pos) {
                        last = Some(pos);
                        let _ = window.set_position(PhysicalPosition::new(pos.0, pos.1));
                    }
                }
                _ => {
                    if FOLLOWER.load(Ordering::SeqCst) == me {
                        let _ = window.emit("perch-lost", ());
                    }
                    break;
                }
            }
            std::thread::sleep(FOLLOW_EVERY);
        }
    });
    Ok(())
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

/// Whether she may walk around on her own (tray → Walk around).
#[tauri::command]
fn walk_enabled(app: AppHandle) -> bool {
    settings::load(&app).walk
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

    let at_login = app.autolaunch().is_enabled().unwrap_or(false);
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", "Show / hide", true, None::<&str>)?,
            &character_menu,
            &CheckMenuItem::with_id(app, "walk", "Walk around", true, settings::load(app).walk, None::<&str>)?,
            &CheckMenuItem::with_id(app, "at_login", "Start at login", true, at_login, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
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
                if window.is_visible().unwrap_or(false) {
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
        "walk" => {
            let mut saved = settings::load(app);
            saved.walk = !saved.walk;
            if settings::save(app, &saved).is_ok() {
                let _ = app.emit("walk", saved.walk);
            }
            refresh_menu(app);
        }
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
            }
        }
    }
}

/// Show another character: save the choice and reload the page, which then loads her.
fn switch_to(app: &AppHandle, id: &str) {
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
            Ok(info) => ask_to_import(&app, root, staged, info),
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
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![cursor_position, resize_by, character_model, walk_enabled, walk_by, surroundings, move_to, follow, unfollow])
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
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("OpenMate")
                .menu(&build_menu(app.handle())?)
                .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
                .build(app)?;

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
