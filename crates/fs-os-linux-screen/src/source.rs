//! Where the windows come from: a list of what the windowing system knows, and the pixels of one window.
//!
//! Pattern: Strategy - the node reads windows only through this trait, so the rules (ours, covered, minimized) are tested with a fake and the
//! foreign crate stays behind one file. No title, application name or path of a window is part of the answer.

use fs_os_contract::RefusedReason;

/// What the windowing system says about one window; measured values only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    /// The id the windowing system gave the window.
    pub id: u64,
    /// The process that owns the window as the windowing SERVER measured it (never a property the window wrote about itself); `None`
    /// when the server cannot say.
    pub pid: Option<u32>,
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
    /// The stacking order of the server as (top-level window, window inside it), each counted from the bottom of the stack: a window
    /// with a larger pair lies over one with a smaller pair.
    pub z: (u32, u32),
    /// The window is minimized or not shown.
    pub minimized: bool,
    /// The facts of the window could be read; a window that could not be read counts as a cover wherever it is above another window.
    pub readable: bool,
}

impl WindowInfo {
    /// Do the two windows share any area?
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        let right = i64::from(self.x) + i64::from(self.width);
        let bottom = i64::from(self.y) + i64::from(self.height);
        let other_right = i64::from(other.x) + i64::from(other.width);
        let other_bottom = i64::from(other.y) + i64::from(other.height);
        i64::from(self.x) < other_right
            && i64::from(other.x) < right
            && i64::from(self.y) < other_bottom
            && i64::from(other.y) < bottom
    }
}

/// The windows of a session.
pub trait WindowSource {
    /// Every window the way can see; `None` when the way cannot reach the windowing system (no display).
    fn windows(&self) -> Option<Vec<WindowInfo>>;

    /// Does the window hold a shown window of another owner than `owner` anywhere below it (an embedded window), or one that cannot
    /// be read? Its pixels would then be in the picture of this window.
    fn holds_other_owner(&self, id: u64, owner: u32) -> bool;

    /// The pixels of one window as RGBA, row by row: width, height, bytes.
    ///
    /// # Errors
    /// `Gone` for a window that is not there any more, `Unlookable` for any other failure of the way.
    fn pixels(&self, id: u64) -> Result<(u32, u32, Vec<u8>), RefusedReason>;
}
