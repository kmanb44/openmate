//! Other apps' windows on Linux with X11 (not Wayland, which does not let apps see them).
//!
//! Desktops that follow the EWMH conventions (GNOME, KDE, XFCE and most others on X11) list
//! their app windows in `_NET_CLIENT_LIST_STACKING`. Without that list (some minimal window
//! managers) the root window's children are used instead.

use std::sync::OnceLock;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, KeyButMask, MapState, Window as XWindow};
use x11rb::rust_connection::RustConnection;

use crate::ledges::Rect;

struct X11 {
    conn: RustConnection,
    root: XWindow,
    stacking: u32,
    active: u32,
    pid: u32,
    state: u32,
    hidden: u32,
    window_type: u32,
    normal: u32,
    dialog: u32,
    frame_extents: u32,
}

/// One connection for the app's lifetime; `None` when there is no X server (or on Wayland).
fn x11() -> Option<&'static X11> {
    static X: OnceLock<Option<X11>> = OnceLock::new();
    X.get_or_init(|| {
        // On a Wayland session her own window is a Wayland window, so X11 positions would not
        // match hers (and X11 sees only the few apps that run through XWayland).
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            && !std::env::var("GDK_BACKEND").is_ok_and(|b| b.contains("x11"));
        if wayland {
            return None;
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok().map(|r| r.atom);
        Some(X11 {
            root,
            stacking: atom("_NET_CLIENT_LIST_STACKING")?,
            active: atom("_NET_ACTIVE_WINDOW")?,
            pid: atom("_NET_WM_PID")?,
            state: atom("_NET_WM_STATE")?,
            hidden: atom("_NET_WM_STATE_HIDDEN")?,
            window_type: atom("_NET_WM_WINDOW_TYPE")?,
            normal: atom("_NET_WM_WINDOW_TYPE_NORMAL")?,
            dialog: atom("_NET_WM_WINDOW_TYPE_DIALOG")?,
            frame_extents: atom("_NET_FRAME_EXTENTS")?,
            conn,
        })
    })
    .as_ref()
}

impl X11 {
    /// A window property as 32-bit values (empty if it is not set).
    fn property(&self, window: XWindow, name: u32) -> Vec<u32> {
        self.conn
            .get_property(false, window, name, AtomEnum::ANY, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(|values| values.collect()))
            .unwrap_or_default()
    }

    /// Where a window is on screen, including its title bar, if it is shown.
    fn rect(&self, window: XWindow) -> Option<Rect> {
        let attributes = self.conn.get_window_attributes(window).ok()?.reply().ok()?;
        if attributes.map_state != MapState::VIEWABLE || attributes.override_redirect {
            return None;
        }
        if self.property(window, self.state).contains(&self.hidden) {
            return None; // minimized
        }
        let geometry = self.conn.get_geometry(window).ok()?.reply().ok()?;
        let origin = self.conn.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
        // The window manager's frame (title bar, borders): left, right, top, bottom.
        let frame = self.property(window, self.frame_extents);
        let [l, r, t, b] = <[u32; 4]>::try_from(frame).unwrap_or([0; 4]).map(|v| v as i32);
        let (x, y) = (origin.dst_x as i32, origin.dst_y as i32);
        Some(Rect {
            left: x - l,
            top: y - t,
            right: x + geometry.width as i32 + r,
            bottom: y + geometry.height as i32 + b,
        })
    }
}

/// Shown app windows, front to back, without hers (`own_pid`, or the window at `own`).
pub fn windows_front_to_back(own_pid: u32, own: Option<Rect>) -> Vec<(u64, Rect)> {
    let Some(x) = x11() else { return Vec::new() };
    // Both lists run from the bottom window to the top one.
    let mut stack = x.property(x.root, x.stacking);
    let listed = !stack.is_empty();
    if !listed {
        stack = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok()).map(|t| t.children).unwrap_or_default();
    }
    stack
        .into_iter()
        .rev()
        .filter(|&w| !x.property(w, x.pid).contains(&own_pid))
        .filter(|&w| {
            // Only ordinary app windows and dialogs, not docks, panels, menus or the desktop.
            let types = x.property(w, x.window_type);
            types.is_empty() || types.contains(&x.normal) || types.contains(&x.dialog)
        })
        .filter_map(|w| Some((w as u64, x.rect(w)?)))
        .filter(|(_, r)| Some(*r) != own && r.right - r.left >= 100 && r.bottom - r.top >= 50)
        .collect()
}

/// Where window `id` is now, or `None` once it is closed, hidden or minimized.
pub fn rect(id: u64) -> Option<Rect> {
    x11()?.rect(id as XWindow)
}

/// Whether the left mouse button is down (X11 reports this during a window manager drag too).
pub fn left_button_down() -> Option<bool> {
    let x = x11()?;
    let pointer = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
    Some(u16::from(pointer.mask) & u16::from(KeyButMask::BUTTON1) != 0)
}

/// The window you are using, from the window manager's `_NET_ACTIVE_WINDOW`.
pub fn active_window(own_pid: u32) -> Option<Rect> {
    let x = x11()?;
    let window = *x.property(x.root, x.active).first()?;
    if window == 0 || x.property(window, x.pid).contains(&own_pid) {
        return None;
    }
    x.rect(window)
}
