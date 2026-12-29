//! The ledger of packages OUR plans installed: a ROOT-owned private folder, one file per package name, written by the helper after an install
//! step ended well. A plan may remove only a package named here, so the plan path can never remove `sudo` or the kernel.
//!
//! Pattern: Repository (a set of names in a root-owned folder, created by the package of the helper, never by this code).

use std::ffi::OsStr;
use std::path::Path;

use fs_core_value::PackageName;
use rustix::fs::{AtFlags, Mode, OFlags};

use super::Reason;
use super::ledger::open_private_folder;

/// The packages the plans of this helper installed.
#[derive(Debug)]
pub struct Installed {
    folder: std::os::fd::OwnedFd,
}

impl Installed {
    /// Opens the folder: a folder owned by `owner` (root in production) that group and others cannot use.
    ///
    /// # Errors
    /// `FolderNotPrivate`, `Io`.
    pub fn open(path: &Path, owner: u32) -> Result<Self, Reason> {
        Ok(Self {
            folder: open_private_folder(path, owner)?,
        })
    }

    /// Whether a plan of this helper installed `name` (and no plan removed it since).
    #[must_use]
    pub fn contains(&self, name: &PackageName) -> bool {
        rustix::fs::statat(
            &self.folder,
            OsStr::new(&name.to_string()),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .is_ok_and(|facts| facts.st_mode & 0o170_000 == 0o100_000)
    }

    /// Records `name` as installed by a plan (idempotent).
    ///
    /// # Errors
    /// `Io`.
    pub fn record(&self, name: &PackageName) -> Result<(), Reason> {
        match rustix::fs::openat(
            &self.folder,
            name.to_string(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(fd) => {
                rustix::fs::fsync(&fd).map_err(|_| Reason::Io)?;
                rustix::fs::fsync(&self.folder).map_err(|_| Reason::Io)
            }
            Err(rustix::io::Errno::EXIST) => Ok(()),
            Err(_) => Err(Reason::Io),
        }
    }

    /// Forgets `name` after a plan removed it.
    ///
    /// # Errors
    /// `Io` (an entry that is already gone is fine).
    pub fn forget(&self, name: &PackageName) -> Result<(), Reason> {
        match rustix::fs::unlinkat(&self.folder, name.to_string(), AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
            Err(_) => Err(Reason::Io),
        }
    }
}
