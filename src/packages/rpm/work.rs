//! Pattern: Specification - whether `rpm` is at work: its transaction lock is held by a process.
//!
//! `rpm` takes a lock on `.rpm.lock` of its database folder while it changes the database (`dnf` goes through it for every
//! transaction). The system lists every lock it holds in `/proc/locks` (readable for everyone), each with the device and the inode of
//! the file: the lock file is looked at (device and inode), never opened, and no lock of ours is taken. Fail closed: a list or a
//! lock file that cannot be read is `Unknown`, which counts as at work.
//!
//! Limit: only the transaction of `rpm` is seen. A `dnf` that is still resolving or downloading and holds no transaction yet reads
//! as idle (the lock of `dnf` itself is not read; card).

use fs_kernel_os::PackageWork;

use crate::packages::rpm::object::Rpm;

/// How `/proc/locks` writes the file of a lock: major and minor of the device in hex, then the inode (`fd:01:5678`).
#[cfg(unix)]
pub(crate) fn written(meta: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    let device = meta.dev();
    let major = ((device >> 8) & 0xfff) | ((device >> 32) & 0xffff_f000);
    let minor = (device & 0xff) | ((device >> 12) & 0xffff_ff00);
    format!("{major:02x}:{minor:02x}:{}", meta.ino())
}

#[cfg(unix)]
fn held(locks: &str, file: &str) -> bool {
    locks
        .lines()
        .any(|line| line.split_whitespace().any(|word| word == file))
}

impl Rpm {
    /// Whether a lock file of `rpm` is held, according to the list of locks of the system.
    #[cfg(unix)]
    pub(crate) fn work(&self) -> PackageWork {
        let Ok(locks) = std::fs::read_to_string(&self.locks) else {
            return PackageWork::Unknown;
        };
        let found: Vec<&std::path::PathBuf> = self
            .lock_files
            .iter()
            .filter(|path| path.exists())
            .collect();
        let mut busy = false;
        for path in found.iter().copied() {
            let Ok(meta) = std::fs::metadata(path) else {
                return PackageWork::Unknown;
            };
            busy |= held(&locks, &written(&meta));
        }
        match (found.is_empty(), busy) {
            (true, _) => PackageWork::Unknown,
            (false, true) => PackageWork::Busy,
            (false, false) => PackageWork::Idle,
        }
    }

    /// Where the system lists no locks the answer is `Unknown`.
    #[cfg(not(unix))]
    pub(crate) fn work(&self) -> PackageWork {
        let _ = &self.lock_files;
        PackageWork::Unknown
    }
}
