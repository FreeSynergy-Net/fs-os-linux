//! The X11 source through the foreign crate `x11rb` (unchanged, no `x11rb` type leaves this file): the windows come from the X SERVER.
//!
//! Pattern: Adapter - `x11rb` behind the trait `WindowSource`. What a window says about itself (`_NET_WM_PID`, a window manager's list) is
//! never trusted: the owner process is measured by the server (the `XRes` extension, local clients only), the stacking order and the
//! windows over ours are read with `QueryTree` of the root (override-redirect windows, notifications and menus included), and a window whose facts
//! cannot be read is listed as unreadable, which counts as a cover. The way is offered only for a plain X11 session: under a Wayland session
//! (`XWayland`: by the environment AND by the server's own extension `XWAYLAND`) native windows are in no X list, so the cover test would
//! be blind and the way answers `None`.
//! UNVERIFIED on a real desktop display: the rows ran against nothing but the fake source; the display rows (`tests/x11_display.rs`) need `Xvfb`.

use fs_os_contract::RefusedReason;
use x11rb::connection::Connection;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, query_client_ids};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, MapState, Window};
use x11rb::rust_connection::RustConnection;

use crate::source::{WindowInfo, WindowSource};

/// The most windows below one window that are looked at; more than that counts as a window of another owner.
const MOST_BELOW: usize = 4096;

/// The windows of one X server.
pub struct X11Windows {
    conn: RustConnection,
    root: Window,
}

impl X11Windows {
    /// The X server of this session (`DISPLAY`); `None` without a display or under a Wayland session.
    #[must_use]
    pub fn from_environment() -> Option<Self> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland");
        if wayland {
            return None;
        }
        Self::connect(None)
    }

    /// The X server named `display` (tests).
    #[cfg(feature = "fake")]
    #[must_use]
    pub fn on_display(display: &str) -> Option<Self> {
        Self::connect(Some(display))
    }

    fn connect(display: Option<&str>) -> Option<Self> {
        let (conn, screen) = RustConnection::connect(display).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        // an XWayland server has the extension of that name: native Wayland windows are in no X list there, so the cover test is blind;
        // a failed query answers the same (never guessed)
        let xwayland = conn.query_extension(b"XWAYLAND").ok()?.reply().ok()?;
        if xwayland.present {
            return None;
        }
        Some(Self { conn, root })
    }

    fn owner(&self, window: Window) -> Option<u32> {
        let spec = ClientIdSpec {
            client: window,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let reply = query_client_ids(&self.conn, &[spec]).ok()?.reply().ok()?;
        reply.ids.first()?.value.first().copied()
    }

    fn info(&self, window: Window, z: (u32, u32)) -> WindowInfo {
        let unreadable = WindowInfo {
            id: u64::from(window),
            pid: None,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            z,
            minimized: false,
            readable: false,
        };
        let (Some(attributes), Some(geometry)) = (
            self.conn
                .get_window_attributes(window)
                .ok()
                .and_then(|c| c.reply().ok()),
            self.conn
                .get_geometry(window)
                .ok()
                .and_then(|c| c.reply().ok()),
        ) else {
            return unreadable;
        };
        let Some(origin) = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return unreadable;
        };
        WindowInfo {
            id: u64::from(window),
            pid: self.owner(window),
            x: i32::from(origin.dst_x),
            y: i32::from(origin.dst_y),
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
            z,
            minimized: attributes.map_state != MapState::VIEWABLE,
            readable: true,
        }
    }

    fn children(&self, window: Window) -> Option<Vec<Window>> {
        Some(self.conn.query_tree(window).ok()?.reply().ok()?.children)
    }

    /// Red, green and blue as the common 32 bit true colour layout (blue in the lowest byte), else the picture is not read.
    fn plain_true_colour(&self) -> bool {
        let setup = self.conn.setup();
        setup.image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST
            && setup.roots.iter().any(|screen| {
                screen
                    .allowed_depths
                    .iter()
                    .filter(|d| d.depth == 24 || d.depth == 32)
                    .flat_map(|d| d.visuals.iter())
                    .any(|v| {
                        v.red_mask == 0x00ff_0000 && v.green_mask == 0xff00 && v.blue_mask == 0xff
                    })
            })
    }
}

impl WindowSource for X11Windows {
    fn windows(&self) -> Option<Vec<WindowInfo>> {
        let mut all = Vec::new();
        // QueryTree lists the children of a window from the bottom of the stack to the top; a client window sits one level below the
        // frame of the window manager, so the children of every top-level window are listed above their frame
        for (at, top) in self.children(self.root)?.into_iter().enumerate() {
            let top_at = u32::try_from(at).ok()?;
            all.push(self.info(top, (top_at, 0)));
            for (inner, child) in self
                .children(top)
                .unwrap_or_default()
                .into_iter()
                .enumerate()
            {
                let inner_at = u32::try_from(inner).ok()?.checked_add(1)?;
                all.push(self.info(child, (top_at, inner_at)));
            }
        }
        Some(all)
    }

    fn holds_other_owner(&self, id: u64, owner: u32) -> bool {
        let Ok(window) = Window::try_from(id) else {
            return true;
        };
        let mut seen = 0_usize;
        let mut open = vec![window];
        while let Some(next) = open.pop() {
            let Some(children) = self.children(next) else {
                return true;
            };
            for child in children {
                seen += 1;
                if seen > MOST_BELOW {
                    return true;
                }
                let shown = self
                    .conn
                    .get_window_attributes(child)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|a| a.map_state == MapState::VIEWABLE);
                match shown {
                    None => return true,
                    Some(false) => {}
                    Some(true) => {
                        if self.owner(child) != Some(owner) {
                            return true;
                        }
                        open.push(child);
                    }
                }
            }
        }
        false
    }

    fn pixels(&self, id: u64) -> Result<(u32, u32, Vec<u8>), RefusedReason> {
        let window = Window::try_from(id).map_err(|_| RefusedReason::Gone)?;
        if !self.plain_true_colour() {
            return Err(RefusedReason::Unlookable);
        }
        let geometry = self
            .conn
            .get_geometry(window)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or(RefusedReason::Gone)?;
        let image = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                window,
                0,
                0,
                geometry.width,
                geometry.height,
                !0,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or(RefusedReason::Unlookable)?;
        let (width, height) = (u32::from(geometry.width), u32::from(geometry.height));
        let wanted = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|n| n.checked_mul(4))
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(RefusedReason::TooLarge)?;
        if image.data.len() != wanted {
            return Err(RefusedReason::Unlookable);
        }
        // blue, green, red, unused -> red, green, blue, opaque
        let rgba = image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], 255])
            .collect();
        Ok((width, height, rgba))
    }
}
