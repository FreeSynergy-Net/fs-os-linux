//! The flags of `apt-get`, ONE reviewed list as data.
//!
//! Pattern: Specification (a fixed list) - every word that reaches `apt-get` as a flag is named here and nowhere else; the marker `--` is
//! no flag but `Argument::EndOfOptions`. A run is built from [`INSTALL`] or [`REMOVE`] only; a test lists [`REVIEWED`], so an added
//! flag fails it. Written with AI help (Claude Sonnet 5.5).

use fs_core_os::Argument;

/// The words before the files of an install: `--no-remove` because apt would otherwise take conflicting packages away without asking.
#[cfg(all(test, fs_core_os_fake))]
pub(crate) const INSTALL: [&str; 3] = ["install", "-y", "--no-remove"];

/// The words before the package of a removal.
pub(crate) const REMOVE: [&str; 2] = ["remove", "-y"];

/// Every flag word of this kind, the reviewed list (a test holds it exactly).
#[cfg(all(test, unix, fs_core_os_fake))]
pub(crate) const REVIEWED: [&str; 4] = ["install", "-y", "--no-remove", "remove"];

/// The flags of `words`, then the end-of-options marker: every package or file after it is read as a positional.
pub(crate) fn before_positionals(words: &[&'static str]) -> Vec<Argument> {
    let mut arguments: Vec<Argument> = words.iter().copied().map(Argument::Flag).collect();
    arguments.push(Argument::EndOfOptions);
    arguments
}
