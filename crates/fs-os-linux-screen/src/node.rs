//! The node: the screen part of Linux for ONE window of our own process.
//!
//! Pattern: Template Method (the contract's `grab`) + Strategy (`WindowSource`). The proof is made here and only here, and only for a
//! window the measured process id says is ours; a window of another program is refused (`NotTrusted`): its consent is a prompt of the host,
//! which is not offered by this way yet.

use fs_core_time::{BootId, Ticks};
use fs_os_contract::sealed::Sealed;
use fs_os_contract::{
    Answer, AwayReason, ConsentKind, ConsentProof, ConsentRequest, Pixels, Refusal, RefusedReason,
    ScreenPart, ScreenTarget, ScreenWays, Spent, WindowFacts, WindowId, away,
};

use crate::boot;
use crate::source::{WindowInfo, WindowSource};

/// The screen way of Linux over a source of windows.
#[derive(Clone, Debug)]
pub struct LinuxScreen<S> {
    source: S,
    process: u32,
}

impl<S: WindowSource> LinuxScreen<S> {
    /// The node over `source`; "ours" is the process that runs this code.
    #[must_use]
    pub fn new(source: S) -> Self {
        Self {
            source,
            process: std::process::id(),
        }
    }

    /// The node over `source` for a stated process id (tests).
    #[must_use]
    pub const fn for_process(source: S, process: u32) -> Self {
        Self { source, process }
    }

    fn find(&self, window: WindowId) -> Answer<(WindowInfo, Vec<WindowInfo>)> {
        let all = self
            .source
            .windows()
            .ok_or(Refusal::Away(AwayReason::NoScreen))?;
        let one = all
            .iter()
            .copied()
            .find(|w| w.id == window.0)
            .ok_or(Refusal::Refused(RefusedReason::Gone))?;
        Ok((one, all))
    }
}

impl<S> Sealed for LinuxScreen<S> {}

impl<S: WindowSource> ScreenPart for LinuxScreen<S> {
    fn ways(&self) -> Answer<ScreenWays> {
        // one window of ours, when the windowing system can be reached; no whole screen, no portal yet
        match self.source.windows() {
            Some(_) => Ok(ScreenWays::new(true, false)),
            None => away(AwayReason::NoScreen),
        }
    }

    fn now(&self) -> Answer<(BootId, Ticks)> {
        boot::now().ok_or(Refusal::Away(AwayReason::NoScreen))
    }

    fn ask_consent(&self, request: ConsentRequest) -> Answer<ConsentProof> {
        let ScreenTarget::Window(window) = request.target else {
            return away(AwayReason::NoScreen);
        };
        let (one, _) = self.find(window)?;
        if one.pid != Some(self.process) {
            return Err(Refusal::Refused(RefusedReason::NotTrusted));
        }
        Ok(ConsentProof::new(
            request.target,
            ConsentKind::OwnWindow,
            request.take,
            self.now()?,
        ))
    }

    fn window_facts(&self, window: WindowId) -> Answer<WindowFacts> {
        let (one, all) = self.find(window)?;
        let embedded = self.source.holds_other_owner(one.id, self.process);
        let covered = embedded
            || all.iter().any(|other| {
                other.id != one.id
                    && !other.minimized
                    && other.z > one.z
                    && (!other.readable || other.overlaps(&one))
            });
        // this source reads the window from the screen, not from its own buffer: a cover would be in the picture
        Ok(WindowFacts::new(
            one.pid == Some(self.process),
            one.minimized,
            covered,
            false,
        ))
    }

    fn pixels_of(&self, spent: &Spent) -> Answer<Pixels> {
        let ScreenTarget::Window(window) = spent.target() else {
            return away(AwayReason::NoScreen);
        };
        // the owner and the cover are read again at the grab: a window id may have been reused since the facts were read
        let facts = self.window_facts(window)?;
        if spent.kind() == ConsentKind::OwnWindow && !facts.ours {
            return Err(Refusal::Refused(RefusedReason::NotOurWindow));
        }
        if facts.minimized {
            return Err(Refusal::Refused(RefusedReason::Minimized));
        }
        if facts.covered && !facts.own_buffer {
            return Err(Refusal::Refused(RefusedReason::Covered));
        }
        let (width, height, rgba) = self.source.pixels(window.0).map_err(Refusal::Refused)?;
        Pixels::new(width, height, rgba).map_err(Refusal::Refused)
    }
}
