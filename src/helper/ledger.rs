//! The ledger of used nonces: a ROOT-owned private folder the helper writes ITSELF, before it runs anything. A nonce marked used on the
//! person's side could be reset by that person, so it would prove nothing.
//!
//! One file per nonce, named by its 32 hex digits, holding the boot-clock second the plan expires; `O_EXCL` makes the claim atomic. The
//! entries are bounded by the plan's expiry: an expired entry is swept at the next claim.
//!
//! Pattern: Repository (one root-owned file per used nonce, claimed atomically).

use std::ffi::OsStr;
use std::io::Read as _;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use fs_core_os::PlanNonce;
use rustix::fs::{AtFlags, Dir, Mode, OFlags};

use super::Reason;

/// The most entries that have not expired.
pub const MAX_LEDGER_ENTRIES: usize = 4096;

/// The open ledger folder.
#[derive(Debug)]
pub struct Ledger {
    folder: OwnedFd,
}

/// Opens `path` as a folder (no link) and judges the OPEN handle: a folder, owned by `owner`, no group or other bits.
pub(super) fn open_private_folder(path: &Path, owner: u32) -> Result<OwnedFd, Reason> {
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Reason::FolderNotPrivate)?;
    let facts = rustix::fs::fstat(&fd).map_err(|_| Reason::Io)?;
    if facts.st_uid != owner || facts.st_mode & 0o077 != 0 {
        return Err(Reason::FolderNotPrivate);
    }
    Ok(fd)
}

impl Ledger {
    /// Opens the ledger folder: a folder owned by `owner` (root in production) that group and others cannot use.
    ///
    /// # Errors
    /// `FolderNotPrivate`, `Io`.
    pub fn open(path: &Path, owner: u32) -> Result<Self, Reason> {
        Ok(Self {
            folder: open_private_folder(path, owner)?,
        })
    }

    /// Claims `nonce` for a plan that expires at `expires` boot-clock seconds; `now` is the boot-clock second now. Expired entries are swept
    /// first. Call this BEFORE anything is run.
    ///
    /// # Errors
    /// `Replayed` (the nonce is in the ledger), `LedgerFull`, `Io`.
    pub fn claim(&self, nonce: &PlanNonce, expires: u64, now: u64) -> Result<(), Reason> {
        let kept = self.sweep(now)?;
        if kept >= MAX_LEDGER_ENTRIES {
            return Err(Reason::LedgerFull);
        }
        let name = nonce.to_hex();
        let fd = rustix::fs::openat(
            &self.folder,
            &name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )
        .map_err(|why| {
            if why == rustix::io::Errno::EXIST {
                Reason::Replayed
            } else {
                Reason::Io
            }
        })?;
        let written =
            rustix::io::write(&fd, expires.to_string().as_bytes()).map_err(|_| Reason::Io)?;
        if written != expires.to_string().len() {
            return Err(Reason::Io);
        }
        rustix::fs::fsync(&fd).map_err(|_| Reason::Io)?;
        rustix::fs::fsync(&self.folder).map_err(|_| Reason::Io)?;
        Ok(())
    }

    /// Removes the entries whose plan expired; answers how many entries remain.
    fn sweep(&self, now: u64) -> Result<usize, Reason> {
        let copy = rustix::io::fcntl_dupfd_cloexec(&self.folder, 0).map_err(|_| Reason::Io)?;
        let mut kept = 0_usize;
        let mut expired: Vec<Vec<u8>> = Vec::new();
        for entry in Dir::new(copy).map_err(|_| Reason::Io)? {
            let entry = entry.map_err(|_| Reason::Io)?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            match self.expiry_of(OsStr::from_bytes(name)) {
                Some(at) if at <= now => expired.push(name.to_vec()),
                _ => kept += 1,
            }
        }
        for name in expired {
            rustix::fs::unlinkat(&self.folder, OsStr::from_bytes(&name), AtFlags::empty())
                .map_err(|_| Reason::Io)?;
        }
        Ok(kept)
    }

    /// The expiry an entry holds; `None` for an entry that does not read (it stays and counts).
    fn expiry_of(&self, name: &OsStr) -> Option<u64> {
        let fd = rustix::fs::openat(
            &self.folder,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?;
        let mut text = String::new();
        std::fs::File::from(fd)
            .take(32)
            .read_to_string(&mut text)
            .ok()?;
        text.parse().ok()
    }
}
