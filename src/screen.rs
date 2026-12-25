//! Taking a picture of a window or a whole screen on Linux: the Wayland portal (the system's own dialog, through `ashpd`) and X11 (through `xcap`).
//!
//! Pattern: Facade over two adapters (plain concrete functions and types, no trait of our own: [`take`] maps one to one onto a trait method
//! `take(what) -> Result<ScreenPicture, ScreenRefusal>` of the kernel's OS part when that is indexed; a Windows crate has its own function). Behind the additive
//! feature `screen`, off by default.
//!
//! The take returns PIXELS only ([`ScreenPicture`]), never a path, and creates no file of its own (the file the portal writes belongs to the system: it is read
//! once, never moved or deleted). A refused or cancelled consent is an error ([`ScreenRefusal`]), never an empty picture. The caller names the target for EACH
//! take ([`ScreenTarget`]): there is no default and nothing is remembered. The consent kind is data ([`ConsentKind`]): the Wayland portal shows the operating
//! system's own dialog; X11 has no such consent, and the caller's texts must say so.

mod picture;
mod portal;
mod refusal;
mod session;
mod x11;

#[cfg(test)]
mod tests;

pub use picture::{ConsentKind, MAX_PICTURE_BYTES, ScreenPicture};
pub use refusal::ScreenRefusal;
pub use session::SessionKind;

/// What the caller wants a picture of. Chosen for each take; there is no default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenTarget {
    /// One window. Wayland: the person picks it in the operating system's own dialog ([`ConsentKind::OsDialog`]). X11: the focused window ([`ConsentKind::None`]).
    Window,
    /// The whole primary screen, with the contents of all programs. X11 only ([`ConsentKind::None`]); on Wayland the person picks in the system's dialog, so
    /// this is [`ScreenRefusal::Unavailable`] there.
    WholeScreen,
}

/// Takes one picture of the target in the session this process runs in.
///
/// # Errors
///
/// [`ScreenRefusal::Cancelled`] or [`ScreenRefusal::Refused`] when the person closes or refuses the system's dialog; [`ScreenRefusal::Away`] when the window or
/// screen is gone or minimized; [`ScreenRefusal::Unavailable`] when this session cannot do it (no portal, no display, a whole screen on Wayland).
pub fn take(what: ScreenTarget) -> Result<ScreenPicture, ScreenRefusal> {
    take_in(SessionKind::detect(), what)
}

pub(crate) fn take_in(
    kind: SessionKind,
    what: ScreenTarget,
) -> Result<ScreenPicture, ScreenRefusal> {
    match (kind, what) {
        (SessionKind::Wayland, ScreenTarget::Window) => portal::ask(),
        (SessionKind::Wayland, ScreenTarget::WholeScreen) => Err(ScreenRefusal::Unavailable),
        (SessionKind::Other, ScreenTarget::Window) => x11::focused_window(),
        (SessionKind::Other, ScreenTarget::WholeScreen) => x11::primary_screen(),
    }
}
