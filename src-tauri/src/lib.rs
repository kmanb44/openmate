use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_window_state::StateFlags;

/// Where the cursor is inside the window, in CSS pixels, or `None` when it is outside.
/// The page needs this from Rust because a click-through window gets no mouse events.
#[tauri::command]
fn cursor_in_window(window: WebviewWindow) -> Option<(f64, f64)> {
    let cursor = window.cursor_position().ok()?;
    let origin = window.inner_position().ok()?;
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().ok()?;
    let (x, y) = (cursor.x - origin.x as f64, cursor.y - origin.y as f64);
    let inside = x >= 0.0 && y >= 0.0 && x < size.width as f64 && y < size.height as f64;
    inside.then(|| (x / scale, y / scale))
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
        // Remember where she was left, and put her back there next launch.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![cursor_in_window])
        .setup(|app| {
            let toggle = MenuItem::with_id(app, "toggle", "Show / hide", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit OpenMate", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("OpenMate")
                .menu(&Menu::with_items(app, &[&toggle, &quit])?)
                .on_menu_event(|app, event| match event.id.as_ref() {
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
