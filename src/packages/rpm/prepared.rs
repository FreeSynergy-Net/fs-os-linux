//! Pattern: Specification - the file `dnf` installs is the file whose facts were read: the SAME bytes, by digest.
//!
//! `prepare` writes the checked bytes into the private folder and remembers their digest by path. Before `rpm -qp` asks the file
//! and again before `dnf` gets it, the file is read and measured again: a file that changed, or that this object never wrote, is
//! refused and nothing runs. Limit: a process of the same person can still swap the file in the folder (mode 0700) between the last
//! measure and the moment `dnf` opens it, so the signature check of `dnf` itself (gpgcheck with the pinned key) is the floor there; the window closes when the facts are read from the bytes in memory (the reader of the
//! format crate) and `dnf` gets a file the person cannot write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use fs_os_contract::OsRefusal;
use sha2::{Digest as _, Sha256};

/// The SHA-256 of `bytes`: the one measure of this kind (the stage entry of the contract holds the same digest).
pub(crate) fn digest_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The digests of the files this object wrote, by path.
#[derive(Default)]
pub(crate) struct Prepared(Mutex<BTreeMap<PathBuf, [u8; 32]>>);

impl Prepared {
    fn map(&self) -> MutexGuard<'_, BTreeMap<PathBuf, [u8; 32]>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `bytes` were written to `path`.
    pub(crate) fn remember(&self, path: &Path, bytes: &[u8]) {
        self.map().insert(path.to_owned(), digest_of(bytes));
    }

    /// The file at `path` is gone.
    pub(crate) fn forget(&self, path: &Path) {
        self.map().remove(path);
    }

    /// The file at `path` holds exactly the bytes this object wrote there.
    ///
    /// # Errors
    /// `Forbidden`: this object never wrote the file (`file-not-prepared`), or it changed since (`file-changed-since-prepared`).
    pub(crate) fn unchanged(&self, path: &Path) -> Result<(), OsRefusal> {
        let Some(expected) = self.map().get(path).cloned() else {
            return Err(OsRefusal::forbidden("file-not-prepared"));
        };
        let changed = || OsRefusal::forbidden("file-changed-since-prepared");
        let now = std::fs::read(path).map_err(|_| changed())?;
        if digest_of(&now) == expected {
            Ok(())
        } else {
            Err(changed())
        }
    }
}
