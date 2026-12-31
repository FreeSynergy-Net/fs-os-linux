//! Why the helper refused, and the ONE answer outward.
//!
//! Pattern: Value Object (a closed list of reasons for the log; one equal refusal for the person).

/// Why the helper refused. For the log of the helper, never for the person's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// The plan bytes are not the plan the person approved (the id differs).
    IdDiffers,
    /// The plan is for another boot.
    OtherBoot,
    /// The plan is for another user than the person the elevation prompt names.
    OtherUser,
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
    /// A remove names a package that no plan of this helper installed.
    NotOurs,
    /// The folder for the copy has less room than the plan's size.
    NoSpace,
    /// The program of a command is not a root-owned regular file below root-owned folders that nobody else can write.
    ToolNotRoot,
    /// A file operation or a start failed.
    Io,
    /// The transaction installed the packages, then writing their names to the ledger of installed names failed: the packages are installed
    /// and unrecorded (a later remove of them is refused as not ours until a repair path exists).
    InstalledButNotRecorded,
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
