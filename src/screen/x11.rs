//! The X11 way through `xcap`: the focused window and the primary screen. There is NO operating-system consent here ([`ConsentKind::None`]). No `xcap` type
//! leaves this file.
//!
//! Pattern: Adapter – the `xcap` crate behind two plain functions.

use super::{ConsentKind, ScreenPicture, ScreenRefusal};

#[allow(clippy::needless_pass_by_value)]
fn unavailable<E>(_reason: E) -> ScreenRefusal {
    ScreenRefusal::Unavailable
}

fn to_picture(image: xcap::image::RgbaImage) -> Result<ScreenPicture, ScreenRefusal> {
    let (width, height) = (image.width(), image.height());
    ScreenPicture::new(width, height, image.into_raw(), ConsentKind::None)
}

/// The primary screen (the first one when none is marked primary).
pub(super) fn primary_screen() -> Result<ScreenPicture, ScreenRefusal> {
    let mut monitors = xcap::Monitor::all().map_err(unavailable)?;
    let at = monitors
        .iter()
        .position(|m| m.is_primary().unwrap_or(false))
        .unwrap_or(0);
    if at >= monitors.len() {
        return Err(ScreenRefusal::Away);
    }
    to_picture(
        monitors
            .swap_remove(at)
            .capture_image()
            .map_err(unavailable)?,
    )
}

/// The focused window; a minimized one is away, no focused window is away too.
pub(super) fn focused_window() -> Result<ScreenPicture, ScreenRefusal> {
    for window in xcap::Window::all().map_err(unavailable)? {
        if window.is_focused().unwrap_or(false) {
            if window.is_minimized().unwrap_or(false) {
                return Err(ScreenRefusal::Away);
            }
            return to_picture(window.capture_image().map_err(unavailable)?);
        }
    }
    Err(ScreenRefusal::Away)
}
