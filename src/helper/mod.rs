//! The install helper: the ONE root-side code of an elevation. The person's UI signs a plan; polkit authenticates; the helper is started
//! with the 64 hex digits of the plan id and nothing else. Everything the helper does is a small function here that takes its places as
//! arguments, so every row runs as a plain person with folders the test owns; the production values (root as the owner, the folders below
//! `/var/lib`) are the constants of the binary.
//!
//! Pattern: Specification (the checks of a plan) + Template Method (the order of a run: check the plan, claim the nonce, copy the staged file,
//! build the command). Nothing here asks a question on a terminal: the consent is the signature over the plan bytes (the plan verifier of the
//! door), checked before these functions are called.
//!
//! The outward answer of every refusal is ONE equal [`Refused`]; the reason ([`Reason`]) is for the helper's own log only.

mod argv;
mod checks;
mod copy;
mod ledger;
mod run;
#[cfg(test)]
mod tests;

pub use argv::{DNF5, command_for};
pub use checks::check_plan;
pub use copy::{StagedCopy, copy_staged};
pub use ledger::{Ledger, MAX_LEDGER_ENTRIES};
pub use run::{Places, ProcessRunner, Runner, run_plan};

/// Why the helper refused. For the log of the helper, never for the person's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// The plan bytes are not the plan the person approved (the id differs).
    IdDiffers,
    /// The plan is for another boot.
    OtherBoot,
    /// The plan holds no longer.
    Expired,
    /// The nonce was claimed before (a replay).
    Replayed,
    /// The ledger holds too many entries that have not expired.
    LedgerFull,
    /// The ledger or the copy folder is not a private folder of the expected owner.
    FolderNotPrivate,
    /// The staged file is not a regular file of the person with one link, or it is too big.
    StagedNotOk,
    /// The digest of the staged file or of its copy is not the digest in the plan.
    DigestDiffers,
    /// The plan does not read, or a step has no command.
    BadPlan,
    /// A step's command ended with a failure.
    StepFailed,
    /// A file operation or a start failed.
    Io,
}

/// The ONE answer outward: a refusal says nothing about why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("refused")
    }
}

impl Reason {
    /// The one outward answer for every reason.
    #[must_use]
    pub const fn outward(self) -> Refused {
        Refused
    }
}
