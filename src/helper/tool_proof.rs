//! The proof that a program is a root-owned file before the helper runs it.
//!
//! Pattern: Decorator - [`ProvenRunner`] wraps any [`Runner`] and proves the program of every line first; the old proof of the tool moved here
//! from the package kind (the kind no longer runs anything). Nothing is cached: the proof is read again at every start, because a program may be
//! replaced between two steps.

use std::ffi::OsString;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};

use super::reason::Reason;
use super::run::Runner;

/// The bits of a mode that let a group or others write.
const GROUP_OTHER_WRITE: u32 = 0o022;

/// Proves that `program` (an absolute path) is a regular file, no link, and that it and every folder from `base` down to it is owned by `owner`
/// and writable by nobody else. `base` itself is trusted (`/` in production; a folder the rows own).
///
/// # Errors
/// `ToolNotRoot` for a relative path, a path outside `base`, a link, a `..`, a folder or file of another owner, or one that a group or others
/// can write; `Io` when a part cannot be read.
pub fn prove_root_tool(base: &Path, program: &Path, owner: u32) -> Result<(), Reason> {
    let below = program
        .strip_prefix(base)
        .map_err(|_| Reason::ToolNotRoot)?;
    let mut here: PathBuf = base.to_path_buf();
    let mut parts = below.components().peekable();
    if parts.peek().is_none() {
        return Err(Reason::ToolNotRoot);
    }
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(Reason::ToolNotRoot);
        };
        here.push(name);
        let meta = std::fs::symlink_metadata(&here).map_err(|_| Reason::Io)?;
        let last = parts.peek().is_none();
        let kind_ok = if last { meta.is_file() } else { meta.is_dir() };
        if !kind_ok || meta.uid() != owner || meta.mode() & GROUP_OTHER_WRITE != 0 {
            return Err(Reason::ToolNotRoot);
        }
    }
    Ok(())
}

/// A [`Runner`] that proves the program of a line before it starts it (or queries it).
#[derive(Debug, Clone)]
pub struct ProvenRunner<R> {
    pub(super) inner: R,
    base: PathBuf,
    owner: u32,
}

impl<R: Runner> ProvenRunner<R> {
    /// `inner` guarded by the proof below `base` for files of `owner` (`/` and root in production).
    #[must_use]
    pub fn new(inner: R, base: &Path, owner: u32) -> Self {
        Self {
            inner,
            base: base.to_path_buf(),
            owner,
        }
    }

    fn prove(&self, line: &[OsString]) -> Result<(), Reason> {
        let program = line.first().ok_or(Reason::Io)?;
        prove_root_tool(&self.base, Path::new(program), self.owner)
    }
}

impl<R: Runner> Runner for ProvenRunner<R> {
    fn run(&self, line: &[OsString]) -> Result<bool, Reason> {
        self.prove(line)?;
        self.inner.run(line)
    }
}
