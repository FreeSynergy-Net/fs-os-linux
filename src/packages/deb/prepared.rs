//! Pattern: Specification - the file `apt-get` installs is the file whose facts were read: the SAME bytes.
//!
//! `prepare` writes the checked bytes into the private folder and remembers them by path. Before `dpkg-deb -f` asks the file and
//! again before `apt-get` gets it, the file is read and compared again: a file that changed, or that this object never wrote, is
//! refused and nothing runs. Limit: a process of the same person can still swap the file in the folder (mode 0700) between the last
//! comparison and the moment `apt-get` opens it; the window closes when the facts are read from the bytes in memory (the reader of
//! the format crate) and `apt-get` gets a file the person cannot write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use fs_kernel_os::OsRefusal;

/// The bytes of the files this object wrote, by path.
#[derive(Default)]
pub(crate) struct Prepared(Mutex<BTreeMap<PathBuf, Vec<u8>>>);

impl Prepared {
    fn map(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Vec<u8>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `bytes` were written to `path`.
    pub(crate) fn remember(&self, path: &Path, bytes: &[u8]) {
        self.map().insert(path.to_owned(), bytes.to_vec());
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
        match std::fs::read(path) {
            Ok(now) if now == expected => Ok(()),
            _ => Err(OsRefusal::forbidden("file-changed-since-prepared")),
        }
    }
}
