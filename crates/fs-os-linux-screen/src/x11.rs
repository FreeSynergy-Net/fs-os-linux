//! The X11 source through the foreign crate `xcap` (unchanged, no `xcap` type leaves this file).
//!
//! Pattern: Adapter - `xcap` behind the trait `WindowSource`. It lists the windows the X server (also XWayland) knows with owner process,
//! edges, stacking order and the minimized flag, and reads one window's pixels. UNVERIFIED on a real display: the stacking order `z`, the
//! owner process id of a window and the pixels of a covered window are what `xcap` 0.9.11 says; no run on X11 was made by this head.

use fs_os_contract::RefusedReason;

use crate::source::{WindowInfo, WindowSource};

/// The windows of the X11 session of this process (`DISPLAY`).
#[derive(Clone, Copy, Debug, Default)]
pub struct X11Windows;

fn info(window: &xcap::Window) -> Option<WindowInfo> {
    Some(WindowInfo {
        id: u64::from(window.id().ok()?),
        pid: window.pid().ok()?,
        x: window.x().ok()?,
        y: window.y().ok()?,
        width: window.width().ok()?,
        height: window.height().ok()?,
        z: window.z().ok()?,
        minimized: window.is_minimized().ok()?,
    })
}

impl WindowSource for X11Windows {
    fn windows(&self) -> Option<Vec<WindowInfo>> {
        // a window whose facts cannot all be read is left out: it is never offered, never grabbed
        Some(xcap::Window::all().ok()?.iter().filter_map(info).collect())
    }

    fn pixels(&self, id: u64) -> Result<(u32, u32, Vec<u8>), RefusedReason> {
        let windows = xcap::Window::all().map_err(|_| RefusedReason::Unlookable)?;
        let window = windows
            .iter()
            .find(|w| w.id().ok().map(u64::from) == Some(id))
            .ok_or(RefusedReason::Gone)?;
        let image = window
            .capture_image()
            .map_err(|_| RefusedReason::Unlookable)?;
        Ok((image.width(), image.height(), image.into_raw()))
    }
}
