//! The picture a take returns: pixels in memory, the size and how the consent was given.
//!
//! Pattern: Value Object – valid by construction (8-bit RGBA, row by row, top to bottom, never empty, bounded); no file, no path.

use super::ScreenRefusal;

/// The most pixel bytes one picture may hold (64 MiB); a larger answer is refused.
pub const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;

/// How the person's consent came about. Data for the caller's texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentKind {
    /// The operating system's own dialog (the Wayland portal) was the person's act.
    OsDialog,
    /// No operating-system consent exists (X11): the caller's texts must say so.
    None,
}

/// One taken picture. The pixels are sensitive: [`Debug`](std::fmt::Debug) shows the size only.
#[derive(Clone, PartialEq, Eq)]
pub struct ScreenPicture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    consent: ConsentKind,
}

impl ScreenPicture {
    /// Builds a picture; the buffer must be exactly `width * height * 4` bytes, not empty and at most [`MAX_PICTURE_BYTES`].
    ///
    /// # Errors
    ///
    /// [`ScreenRefusal::Unavailable`] when a side is zero, the length does not match or the buffer is too large.
    pub fn new(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        consent: ConsentKind,
    ) -> Result<Self, ScreenRefusal> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if width == 0
            || height == 0
            || expected != Some(rgba.len())
            || rgba.len() as u64 > MAX_PICTURE_BYTES
        {
            return Err(ScreenRefusal::Unavailable);
        }
        Ok(ScreenPicture {
            width,
            height,
            rgba,
            consent,
        })
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels, 8-bit RGBA.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Hands the pixel buffer over (the caller owns it from here).
    #[must_use]
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    /// How the consent came about.
    #[must_use]
    pub fn consent(&self) -> ConsentKind {
        self.consent
    }
}

impl std::fmt::Debug for ScreenPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ScreenPicture({}x{}, {:?}, pixels hidden)",
            self.width, self.height, self.consent
        )
    }
}
