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

/// Visible, normal app windows other than hers, front to back.
#[cfg(windows)]
fn others_front_to_back(own: &WebviewWindow) -> Vec<Window> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowTextLengthW, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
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
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || GetWindowTextLengthW(hwnd) == 0 {
                return None;
            }
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
                return None;
            }
            // Hidden store apps and windows on other virtual desktops are "cloaked".
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
            if cloaked != 0 {
                return None;
            }
            // The desktop itself is a window too.
            let mut class = [0u16; 16];
            let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            if class == "Progman" || class == "WorkerW" {
                return None;
            }
            // The visible frame, without the invisible resize border.
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let size = std::mem::size_of::<RECT>() as u32;
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as _, size) != 0 {
                return None;
            }
            let rect = Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
            (rect.right - rect.left >= 100 && rect.bottom - rect.top >= 50)
                .then_some(Window { id: hwnd as usize as u64, rect })
        })
        .collect()
}

/// Visible, normal app windows other than hers, front to back.
#[cfg(target_os = "macos")]
fn others_front_to_back(own: &WebviewWindow) -> Vec<Window> {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::number::CFNumber;
    use core_foundation::string::{CFString, CFStringRef};
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer,
        kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly, kCGWindowNumber,
        kCGWindowOwnerPID,
    };

    type Dict = CFDictionary<CFString, CFType>;
    let key = |k: CFStringRef| unsafe { CFString::wrap_under_get_rule(k) };
    let number = |d: &Dict, k: &CFString| d.find(k).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64());

    // Window bounds are in points; her window's position is in physical pixels.
    let scale = own.scale_factor().unwrap_or(1.0);
    let own_pid = std::process::id() as f64;
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let Some(list) = copy_window_info(options, kCGNullWindowID) else { return Vec::new() };
    let (layer, pid, alpha, bounds, id) = unsafe {
        (key(kCGWindowLayer), key(kCGWindowOwnerPID), key(kCGWindowAlpha), key(kCGWindowBounds), key(kCGWindowNumber))
    };
    let (x, y, w, h) = (
        CFString::from_static_string("X"),
        CFString::from_static_string("Y"),
        CFString::from_static_string("Width"),
        CFString::from_static_string("Height"),
    );

    // The list comes front to back.
    list.iter()
        .filter_map(|item| {
            let d: Dict = unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
            // Layer 0 holds normal app windows (not the menu bar, Dock or panels like hers).
            if number(&d, &layer)? != 0.0 || number(&d, &pid)? == own_pid || number(&d, &alpha)? <= 0.0 {
                return None;
            }
            let b = d.find(&bounds)?;
            let b: Dict = unsafe { CFDictionary::wrap_under_get_rule(b.as_CFTypeRef() as CFDictionaryRef) };
            let px = |v: f64| (v * scale).round() as i32;
            let (left, top) = (number(&b, &x)?, number(&b, &y)?);
            let (width, height) = (number(&b, &w)?, number(&b, &h)?);
            let rect = Rect { left: px(left), top: px(top), right: px(left + width), bottom: px(top + height) };
            (width >= 100.0 && height >= 50.0).then_some(Window { id: number(&d, &id)? as u64, rect })
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn others_front_to_back(_own: &WebviewWindow) -> Vec<Window> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: u64, left: i32, top: i32, right: i32, bottom: i32) -> Window {
        Window { id, rect: Rect { left, top, right, bottom } }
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
