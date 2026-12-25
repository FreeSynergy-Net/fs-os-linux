//! Why a take gave no picture.
//!
//! Pattern: Value Object – a typed reason; every refusal is an error, never an empty picture.

use std::fmt;

/// The reasons a take returns nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScreenRefusal {
    /// The window or the screen is gone, or minimized and cannot be taken.
    Away,
    /// The consent was not given: the system answered "no", or the answer was no valid picture.
    Refused,
    /// The person closed the system's dialog.
    Cancelled,
    /// This session cannot take a picture: no portal, no display, or a target that does not fit the session.
    Unavailable,
}

impl fmt::Display for ScreenRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ScreenRefusal::Away => "the window or screen is away",
            ScreenRefusal::Refused => "the consent was refused",
            ScreenRefusal::Cancelled => "the person cancelled the system's dialog",
            ScreenRefusal::Unavailable => "no picture can be taken in this session",
        })
    }
}

impl std::error::Error for ScreenRefusal {}
