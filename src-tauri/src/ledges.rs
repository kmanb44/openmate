//! Other apps' windows, so she can sit on their top edges.
//!
//! All coordinates are physical screen pixels. Supported on Windows and macOS; elsewhere
//! (Linux) the list is empty and she simply never sits on a window.

use serde::Serialize;
use tauri::WebviewWindow;

/// Shortest stretch of visible edge she will sit on, in physical pixels.
const MIN_LEDGE: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Another app's window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Window {
    pub id: u64,
    pub rect: Rect,
}

/// A stretch of a window's top edge that no window in front of it covers.
#[derive(Debug, PartialEq, Serialize)]
pub struct Ledge {
    pub id: u64,
    pub left: i32,
    pub right: i32,
    pub top: i32,
}

/// What is around her: other windows (front to back), the visible parts of their top
/// edges, and the top and bottom of her monitor's work area.
#[derive(Serialize)]
pub struct Surroundings {
    pub windows: Vec<Window>,
    pub ledges: Vec<Ledge>,
    pub ceiling: i32,
    pub floor: i32,
}

pub fn surroundings(window: &WebviewWindow) -> tauri::Result<Surroundings> {
    let area = window.current_monitor()?.map(|m| *m.work_area());
    let (ceiling, floor) = match area {
        Some(a) => (a.position.y, a.position.y + a.size.height as i32),
        None => (0, 0),
    };
    let windows = others_front_to_back(window);
    let ledges = visible_edges(&windows);
    Ok(Surroundings { windows, ledges, ceiling, floor })
}

/// The parts of each window's top edge that no window in front of it covers.
/// `windows` is ordered front to back.
pub fn visible_edges(windows: &[Window]) -> Vec<Ledge> {
    let mut ledges = Vec::new();
    for (i, w) in windows.iter().enumerate() {
        let mut parts = vec![(w.rect.left, w.rect.right)];
        for front in &windows[..i] {
            let f = front.rect;
            if f.top <= w.rect.top && w.rect.top < f.bottom {
                parts = parts
                    .into_iter()
                    .flat_map(|(l, r)| [(l, r.min(f.left)), (l.max(f.right), r)])
                    .filter(|(l, r)| r > l)
                    .collect();
            }
        }
        ledges.extend(
            parts
                .into_iter()
                .filter(|(l, r)| r - l >= MIN_LEDGE)
                .map(|(left, right)| Ledge { id: w.id, left, right, top: w.rect.top }),
        );
    }
    ledges
}

/// Whether the top edge of window `id` can be seen at `x`, the place she sits.
pub fn edge_visible_at(own: &WebviewWindow, id: u64, x: i32) -> bool {
    has_edge_at(&visible_edges(&others_front_to_back(own)), id, x)
}

fn has_edge_at(ledges: &[Ledge], id: u64, x: i32) -> bool {
    ledges.iter().any(|l| l.id == id && l.left <= x && x <= l.right)
}

/// After a crash or a forced kill her old tray icon stays until the mouse passes over it, because
/// only then does Windows notice its app is gone. So pass over the tray icons for it, without
/// touching the real mouse. Windows 10's tray; Windows 11 has no such toolbars, so nothing happens.
#[cfg(windows)]
pub fn clear_dead_tray_icons() {
    use std::ptr::null;
    use windows_sys::w;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetClientRect, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_MOUSEMOVE,
    };
    const STEP: usize = 12; // well under the size of an icon
    // Wait for each one: adding her new icon while the old one is still going away can lose the new
    // one. The timeout is so a hung taskbar cannot hold her up.
    unsafe {
        let child = |parent, class| FindWindowExW(parent, std::ptr::null_mut(), class, null());
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), null());
        let pager = child(child(taskbar, w!("TrayNotifyWnd")), w!("SysPager"));
        let overflow = FindWindowW(w!("NotifyIconOverflowWindow"), null());
        let toolbars: [HWND; 2] = [child(pager, w!("ToolbarWindow32")), child(overflow, w!("ToolbarWindow32"))];
        for toolbar in toolbars {
            let mut size = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if toolbar.is_null() || GetClientRect(toolbar, &mut size) == 0 {
                continue;
            }
            for y in (0..size.bottom as usize).step_by(STEP) {
                for x in (0..size.right as usize).step_by(STEP) {
                    let mut result = 0;
                    SendMessageTimeoutW(toolbar, WM_MOUSEMOVE, 0, (y << 16 | x) as isize, SMTO_ABORTIFHUNG, 100, &mut result);
                }
            }
        }
    }
}

/// Whether the main mouse button is down, anywhere on the screen. `None` if this system cannot
/// tell (Wayland). The primary button, so it stays right when left and right are swapped.
#[cfg(windows)]
pub fn primary_button_down() -> Option<bool> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        Some(GetAsyncKeyState(button as i32) as u16 & 0x8000 != 0)
    }
}

#[cfg(target_os = "macos")]
pub fn primary_button_down() -> Option<bool> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }
    const COMBINED_SESSION_STATE: i32 = 0;
    const LEFT_BUTTON: u32 = 0;
    Some(unsafe { CGEventSourceButtonState(COMBINED_SESSION_STATE, LEFT_BUTTON) })
}

#[cfg(target_os = "linux")]
pub fn primary_button_down() -> Option<bool> {
    crate::x11::left_button_down()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn primary_button_down() -> Option<bool> {
    None
}

/// Move her window to `(x, y)` now, from any thread. Tauri's `set_position` goes through the app's
/// main thread and then a queued message before the window moves, so while she follows a window
/// she landed a varying part of a screen refresh late: a jitter.
#[cfg(windows)]
pub fn move_window(own: &WebviewWindow, x: i32, y: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
    if let Ok(hwnd) = own.hwnd() {
        unsafe { SetWindowPos(hwnd.0 as _, std::ptr::null_mut(), x, y, 0, 0, SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
}

#[cfg(not(windows))]
pub fn move_window(own: &WebviewWindow, x: i32, y: i32) {
    let _ = own.set_position(tauri::PhysicalPosition::new(x, y));
}

/// Visible, normal app windows other than hers, front to back.
#[cfg(windows)]
fn others_front_to_back(own: &WebviewWindow) -> Vec<Window> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowTextLengthW, GWL_EXSTYLE,
        WS_EX_TOOLWINDOW,
    };

    unsafe extern "system" fn collect(hwnd: HWND, found: LPARAM) -> BOOL {
        unsafe { (*(found as *mut Vec<HWND>)).push(hwnd) };
        1
    }

    let own = own.hwnd().map(|h| h.0 as usize).unwrap_or(0);
    let mut all: Vec<HWND> = Vec::new();
    // Top-level windows come in z-order, front first.
    unsafe { EnumWindows(Some(collect), &mut all as *mut Vec<HWND> as LPARAM) };

    all.into_iter()
        .filter(|&hwnd| hwnd as usize != own)
        .filter_map(|hwnd| unsafe {
            if GetWindowTextLengthW(hwnd) == 0 {
                return None;
            }
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
                return None;
            }
            // The desktop itself is a window too.
            let mut class = [0u16; 16];
            let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            if class == "Progman" || class == "WorkerW" {
                return None;
            }
            let id = hwnd as usize as u64;
            let rect = rect(id, 1.0)?;
            (rect.right - rect.left >= 100 && rect.bottom - rect.top >= 50).then_some(Window { id, rect })
        })
        .collect()
}

/// The app window in front (the one you are using), if it is not hers or the desktop.
#[cfg(windows)]
pub fn front_window(own: &WebviewWindow) -> Option<Rect> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    let own = own.hwnd().map(|h| h.0 as usize).unwrap_or(0);
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || hwnd as usize == own {
            return None;
        }
        let mut class = [0u16; 16];
        let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if class == "Progman" || class == "WorkerW" || class == "Shell_TrayWnd" {
            return None;
        }
        rect(hwnd as usize as u64, 1.0)
    }
}

/// Where a window is right now, or `None` once it is closed, hidden or minimized.
/// Cheap enough to call many times a second. `id` comes from [`surroundings`];
/// `scale` (her window's scale factor) is only needed on macOS.
#[cfg(windows)]
pub fn rect(id: u64, _scale: f64) -> Option<Rect> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, IsWindowVisible};

    let hwnd = id as usize as HWND;
    unsafe {
        if IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return None;
        }
        // Hidden store apps and windows on other virtual desktops are "cloaked".
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
        if cloaked != 0 {
            return None;
        }
        // The visible frame, without the invisible resize border.
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let size = std::mem::size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as _, size) != 0 {
            return None;
        }
        Some(Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
    }
}

/// Visible, normal app windows other than hers, front to back.
#[cfg(target_os = "macos")]
fn others_front_to_back(own: &WebviewWindow) -> Vec<Window> {
    use core_graphics::window::{
        kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
    };
    let scale = own.scale_factor().unwrap_or(1.0);
    let own_pid = std::process::id() as f64;
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    mac::windows(options, kCGNullWindowID, scale)
        .into_iter()
        // Layer 0 holds normal app windows (not the menu bar, Dock or panels like hers).
        .filter(|w| w.layer == 0.0 && w.pid != own_pid && w.alpha > 0.0)
        .filter(|w| w.rect.right - w.rect.left >= (100.0 * scale) as i32 && w.rect.bottom - w.rect.top >= (50.0 * scale) as i32)
        .map(|w| Window { id: w.id, rect: w.rect })
        .collect()
}

/// Where a window is right now, or `None` once it is closed, hidden or minimized.
/// Cheap enough to call many times a second. `id` comes from [`surroundings`];
/// `scale` is her window's scale factor (window bounds come in points).
#[cfg(target_os = "macos")]
pub fn rect(id: u64, scale: f64) -> Option<Rect> {
    use core_graphics::window::kCGWindowListOptionIncludingWindow;
    mac::windows(kCGWindowListOptionIncludingWindow, id as u32, scale)
        .into_iter()
        .find(|w| w.id == id && w.on_screen)
        .map(|w| w.rect)
}

/// The app window in front (the one you are using), if it is not hers.
#[cfg(target_os = "macos")]
pub fn front_window(own: &WebviewWindow) -> Option<Rect> {
    others_front_to_back(own).first().map(|w| w.rect)
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Rect;
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::number::CFNumber;
    use core_foundation::string::{CFString, CFStringRef};
    use core_graphics::window::{
        copy_window_info, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer,
        kCGWindowNumber, kCGWindowOwnerPID, CGWindowID, CGWindowListOption,
    };

    pub struct Info {
        pub id: u64,
        pub rect: Rect,
        pub layer: f64,
        pub pid: f64,
        pub alpha: f64,
        pub on_screen: bool,
    }

    type Dict = CFDictionary<CFString, CFType>;

    fn number(d: &Dict, k: &CFString) -> Option<f64> {
        d.find(k).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64())
    }

    /// Windows as CoreGraphics lists them (front to back), with bounds in physical pixels.
    pub fn windows(options: CGWindowListOption, relative_to: CGWindowID, scale: f64) -> Vec<Info> {
        let key = |k: CFStringRef| unsafe { CFString::wrap_under_get_rule(k) };
        let Some(list) = copy_window_info(options, relative_to) else { return Vec::new() };
        let (layer, pid, alpha, bounds, id, on_screen) = unsafe {
            (
                key(kCGWindowLayer),
                key(kCGWindowOwnerPID),
                key(kCGWindowAlpha),
                key(kCGWindowBounds),
                key(kCGWindowNumber),
                key(kCGWindowIsOnscreen),
            )
        };
        let (x, y, w, h) = (
            CFString::from_static_string("X"),
            CFString::from_static_string("Y"),
            CFString::from_static_string("Width"),
            CFString::from_static_string("Height"),
        );
        list.iter()
            .filter_map(|item| {
                let d: Dict = unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
                let b = d.find(&bounds)?;
                let b: Dict = unsafe { CFDictionary::wrap_under_get_rule(b.as_CFTypeRef() as CFDictionaryRef) };
                // Bounds are in points; her window's position is in physical pixels.
                let px = |v: f64| (v * scale).round() as i32;
                let (left, top) = (number(&b, &x)?, number(&b, &y)?);
                let (width, height) = (number(&b, &w)?, number(&b, &h)?);
                Some(Info {
                    id: number(&d, &id)? as u64,
                    rect: Rect { left: px(left), top: px(top), right: px(left + width), bottom: px(top + height) },
                    layer: number(&d, &layer).unwrap_or(0.0),
                    pid: number(&d, &pid).unwrap_or(0.0),
                    alpha: number(&d, &alpha).unwrap_or(1.0),
                    on_screen: d
                        .find(&on_screen)
                        .and_then(|v| v.downcast::<CFBoolean>())
                        .is_some_and(bool::from),
                })
            })
            .collect()
    }
}

/// Visible, normal app windows other than hers, front to back (X11 only; none on Wayland).
#[cfg(target_os = "linux")]
fn others_front_to_back(own: &WebviewWindow) -> Vec<Window> {
    let own_rect = match (own.outer_position(), own.outer_size()) {
        (Ok(p), Ok(s)) => Some(Rect { left: p.x, top: p.y, right: p.x + s.width as i32, bottom: p.y + s.height as i32 }),
        _ => None,
    };
    crate::x11::windows_front_to_back(std::process::id(), own_rect)
        .into_iter()
        .map(|(id, rect)| Window { id, rect })
        .collect()
}

/// Where a window is right now, or `None` once it is closed, hidden or minimized.
#[cfg(target_os = "linux")]
pub fn rect(id: u64, _scale: f64) -> Option<Rect> {
    crate::x11::rect(id)
}

/// The app window in front (the one you are using), if it is not hers.
#[cfg(target_os = "linux")]
pub fn front_window(_own: &WebviewWindow) -> Option<Rect> {
    crate::x11::active_window(std::process::id())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn others_front_to_back(_own: &WebviewWindow) -> Vec<Window> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn rect(_id: u64, _scale: f64) -> Option<Rect> {
    None
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn front_window(_own: &WebviewWindow) -> Option<Rect> {
    None
}

/// Whether `window` covers one of the monitors completely (a full-screen app or video).
pub fn covers_a_monitor(window: Rect, monitors: &[Rect]) -> bool {
    monitors.iter().any(|m| {
        window.left <= m.left && window.top <= m.top && window.right >= m.right && window.bottom >= m.bottom
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: u64, left: i32, top: i32, right: i32, bottom: i32) -> Window {
        Window { id, rect: Rect { left, top, right, bottom } }
    }

    #[test]
    fn only_a_window_covering_a_whole_monitor_counts_as_full_screen() {
        let monitors = [Rect { left: 0, top: 0, right: 1920, bottom: 1080 }, Rect { left: 1920, top: 0, right: 4480, bottom: 1440 }];
        let maximized = Rect { left: 0, top: 0, right: 1920, bottom: 1040 }; // taskbar still shows
        let full = Rect { left: 1920, top: 0, right: 4480, bottom: 1440 };
        assert!(!covers_a_monitor(maximized, &monitors));
        assert!(covers_a_monitor(full, &monitors));
    }

    #[test]
    fn an_uncovered_window_has_its_whole_top_edge() {
        let ledges = visible_edges(&[win(1, 100, 200, 900, 700)]);
        assert_eq!(ledges, vec![Ledge { id: 1, left: 100, right: 900, top: 200 }]);
    }

    #[test]
    fn a_window_in_front_hides_part_of_the_edge_behind_it() {
        // Window 1 is in front and covers the middle of window 2's top edge.
        let ledges = visible_edges(&[win(1, 400, 100, 600, 500), win(2, 100, 200, 900, 700)]);
        assert_eq!(
            ledges,
            vec![
                Ledge { id: 1, left: 400, right: 600, top: 100 },
                Ledge { id: 2, left: 100, right: 400, top: 200 },
                Ledge { id: 2, left: 600, right: 900, top: 200 },
            ]
        );
    }

    #[test]
    fn she_only_counts_as_on_an_edge_where_it_can_be_seen() {
        // Window 1 covers the middle of window 2's top edge.
        let ledges = visible_edges(&[win(1, 400, 100, 600, 500), win(2, 100, 200, 900, 700)]);
        assert!(has_edge_at(&ledges, 2, 300));
        assert!(!has_edge_at(&ledges, 2, 500));
        assert!(has_edge_at(&ledges, 2, 700));
        assert!(!has_edge_at(&ledges, 3, 300), "a window no longer listed");
    }

    #[test]
    fn a_window_behind_does_not_hide_anything() {
        let ledges = visible_edges(&[win(1, 100, 200, 900, 700), win(2, 0, 100, 1000, 800)]);
        assert_eq!(ledges[0], Ledge { id: 1, left: 100, right: 900, top: 200 });
        // Window 2's edge is above window 1, so nothing covers it.
        assert_eq!(ledges[1], Ledge { id: 2, left: 0, right: 1000, top: 100 });
    }

    #[test]
    fn a_fully_covered_edge_and_tiny_leftovers_are_dropped() {
        let ledges = visible_edges(&[
            win(1, 0, 0, 1000, 1000),   // covers window 2 completely
            win(2, 100, 200, 900, 700),
            win(3, 1000, 50, 1500, 900),
            win(4, 1010, 300, 1520, 800), // only 20 px of its edge sticks out past window 3
        ]);
        assert_eq!(ledges.iter().map(|l| l.id).collect::<Vec<_>>(), vec![1, 3]);
    }
}
