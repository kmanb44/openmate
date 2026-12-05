use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_window_state::StateFlags;

/// Where the cursor is inside the window, in CSS pixels, or `None` when it is outside.
/// The page needs this from Rust because a click-through window gets no mouse events.
/// An error means the cursor cannot be read at all (Wayland does not allow it),
/// so the page keeps her clickable instead of guessing.
#[tauri::command]
fn cursor_in_window(window: WebviewWindow) -> Result<Option<(f64, f64)>, String> {
    let cursor = window.cursor_position().map_err(|e| e.to_string())?;
    let origin = window.inner_position().map_err(|e| e.to_string())?;
    let size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let (x, y) = (cursor.x - origin.x as f64, cursor.y - origin.y as f64);
    let inside = x >= 0.0 && y >= 0.0 && x < size.width as f64 && y < size.height as f64;
    Ok(inside.then(|| (x / scale, y / scale)))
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
        .invoke_handler(tauri::generate_handler![cursor_in_window, resize_by])
        .setup(|app| {
            let toggle = MenuItem::with_id(app, "toggle", "Show / hide", true, None::<&str>)?;
            let at_login = CheckMenuItem::with_id(
                app,
                "at_login",
                "Start at login",
                true,
                app.autolaunch().is_enabled().unwrap_or(false),
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "quit", "Quit OpenMate", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&toggle, &at_login, &PredefinedMenuItem::separator(app)?, &quit],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("OpenMate")
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "at_login" => {
                        // The menu has already flipped the tick; make the system match it,
                        // and show the real state if that failed.
                        let autostart = app.autolaunch();
                        let _ = if at_login.is_checked().unwrap_or(false) {
                            autostart.enable()
                        } else {
                            autostart.disable()
                        };
                        let _ = at_login.set_checked(autostart.is_enabled().unwrap_or(false));
                    }
                    "toggle" => {
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                            }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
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
