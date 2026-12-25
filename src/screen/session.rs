//! Which kind of graphical session this is, read once at the edge.
//!
//! Pattern: Value Object – the facts of the session; the look-up of variables is a closure so a row needs no environment.

/// The session a take runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    /// Wayland: the system's own dialog is the only way.
    Wayland,
    /// Anything else (X11): windows and screens are listed and taken by id.
    Other,
}

impl SessionKind {
    /// Reads `WAYLAND_DISPLAY` and `XDG_SESSION_TYPE` through the caller's look-up.
    #[must_use]
    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Self {
        let set = |name| var(name).is_some_and(|v| !v.is_empty());
        if set("WAYLAND_DISPLAY") || var("XDG_SESSION_TYPE").as_deref() == Some("wayland") {
            SessionKind::Wayland
        } else {
            SessionKind::Other
        }
    }

    /// Reads the process environment.
    #[must_use]
    pub fn detect() -> Self {
        Self::from_vars(|name| std::env::var(name).ok())
    }
}
