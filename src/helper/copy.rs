//! The staged file: opened below the person's staging folder, copied into a root-owned folder, and measured AGAIN as the copy. Only the copy
//! is handed to the package tool, so the tool never opens the person's path (a swap after the check cannot reach it).
//!
//! Pattern: Template Method (open below the folder handle, copy, measure the copy again).

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use fs_core_os::StagedName;
use fs_core_value::Digest;
use rustix::fs::{Mode, OFlags};
use sha2::{Digest as _, Sha256};

use super::Reason;
use super::ledger::open_private_folder;

/// The biggest staged file the helper copies.
pub const MAX_STAGED_BYTES: u64 = 1 << 30;

/// A copy the helper made and measured: the path to hand to the tool.
#[derive(Debug, PartialEq, Eq)]
pub struct StagedCopy {
    path: PathBuf,
}

impl StagedCopy {
    /// The absolute path of the copy.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn digest_of(sum: Sha256) -> Digest {
    Digest::from_bytes(sum.finalize().into())
}

/// Copies the staged file `name` of the folder `staging` (owned by `person`) into the private folder `into` (owned by `helper_owner`, root in
/// production) as `<digest>.rpm`, and checks the digest of the COPY, read again from the opened copy.
///
/// # Errors
/// `FolderNotPrivate` (either folder), `StagedNotOk` (not a regular file of `person` with one link, or over [`MAX_STAGED_BYTES`]), `DigestDiffers`
/// (the file as read, or the copy as read again), `Io`. A copy that failed is removed.
pub fn copy_staged(
    staging: &Path,
    name: &StagedName,
    digest: &Digest,
    size: u64,
    person: u32,
    into: &Path,
    helper_owner: u32,
) -> Result<StagedCopy, Reason> {
    let source_folder = open_private_folder(staging, person)?;
    let target_folder = open_private_folder(into, helper_owner)?;
    let source = open_staged(&source_folder, OsStr::new(name.as_str()), person, size)?;
    let room = rustix::fs::fstatvfs(&target_folder).map_err(|_| Reason::Io)?;
    if room.f_bavail.saturating_mul(room.f_frsize) < size {
        return Err(Reason::NoSpace);
    }
    let file_name = format!("{digest}.rpm");
    let copy = rustix::fs::openat(
        &target_folder,
        &file_name,
        OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    )
    .map_err(|_| Reason::Io)?;
    let undo = |why: Reason| {
        let _ = rustix::fs::unlinkat(&target_folder, &file_name, rustix::fs::AtFlags::empty());
        why
    };
    let mut copy = File::from(copy);
    let mut sum = Sha256::new();
    let mut input = File::from(source).take(MAX_STAGED_BYTES + 1);
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = input.read(&mut buffer).map_err(|_| undo(Reason::Io))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > MAX_STAGED_BYTES {
            return Err(undo(Reason::StagedNotOk));
        }
        sum.update(&buffer[..read]);
        copy.write_all(&buffer[..read])
            .map_err(|_| undo(Reason::Io))?;
    }
    if total != size {
        return Err(undo(Reason::StagedNotOk));
    }
    if digest_of(sum) != *digest {
        return Err(undo(Reason::DigestDiffers));
    }
    copy.sync_all().map_err(|_| undo(Reason::Io))?;
    // The copy is measured again from the OPEN copy, so what the tool gets is what was checked.
    let facts = rustix::fs::fstat(&copy).map_err(|_| undo(Reason::Io))?;
    if facts.st_uid != helper_owner || facts.st_nlink != 1 || facts.st_mode & 0o077 != 0 {
        return Err(undo(Reason::StagedNotOk));
    }
    let mut again = Sha256::new();
    let mut reread = File::from(
        rustix::fs::openat(
            &target_folder,
            &file_name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| undo(Reason::Io))?,
    );
    loop {
        let read = reread.read(&mut buffer).map_err(|_| undo(Reason::Io))?;
        if read == 0 {
            break;
        }
        again.update(&buffer[..read]);
    }
    if digest_of(again) != *digest {
        return Err(undo(Reason::DigestDiffers));
    }
    Ok(StagedCopy {
        path: into.join(&file_name),
    })
}

/// Opens the staged file below the folder handle (no link, no wait) and judges the OPEN handle.
fn open_staged(folder: &OwnedFd, name: &OsStr, person: u32, size: u64) -> Result<OwnedFd, Reason> {
    let fd = rustix::fs::openat(
        folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Reason::StagedNotOk)?;
    let facts = rustix::fs::fstat(&fd).map_err(|_| Reason::Io)?;
    let regular = facts.st_mode & 0o170_000 == 0o100_000;
    let found = u64::try_from(facts.st_size).unwrap_or(u64::MAX);
    if !regular
        || facts.st_uid != person
        || facts.st_nlink != 1
        || found > MAX_STAGED_BYTES
        || found != size
    {
        return Err(Reason::StagedNotOk);
    }
    Ok(fd)
}
