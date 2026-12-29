//! What root may open of a person's: the home from the passwd entry of the person's user id (never from the environment), then folders and
//! files below it, every step judged on the OPEN handle. Nothing below the home is followed through a link; the home itself may be one (it is
//! the system's own entry).
//!
//! Pattern: Chain of checks (each component of the way is opened from the one before it, no link, owner and mode read from the handle).

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read as _;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags};

use super::Reason;

/// The home folder of user `uid` from the passwd file at `passwd` (`name:x:uid:gid:gecos:home:shell`): the FIRST entry with that id; an
/// absolute home without a NUL or a line break.
///
/// # Errors
/// `Io` when the file cannot be read, `FolderNotPrivate` when no entry names `uid` or its home is not an absolute path.
pub fn passwd_home(passwd: &Path, uid: u32) -> Result<PathBuf, Reason> {
    let mut text = String::new();
    File::open(passwd)
        .and_then(|file| file.take(1 << 20).read_to_string(&mut text))
        .map_err(|_| Reason::Io)?;
    let wanted = uid.to_string();
    for line in text.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() >= 6 && fields[2] == wanted {
            let home = fields[5];
            return if home.starts_with('/') && !home.contains('\0') {
                Ok(PathBuf::from(home))
            } else {
                Err(Reason::FolderNotPrivate)
            };
        }
    }
    Err(Reason::FolderNotPrivate)
}

/// A folder of the person: opens `home` (a link is accepted here), then each of `components` from the one before it with no link, and
/// judges every folder on its handle: owned by `uid`, not writable by group or others.
///
/// # Errors
/// `FolderNotPrivate` for a link, a missing folder, another owner or a group/other-writable folder; `Io` for the rest.
pub fn open_person_folder(home: &Path, components: &[&str], uid: u32) -> Result<OwnedFd, Reason> {
    let mut folder = rustix::fs::open(
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Reason::FolderNotPrivate)?;
    judge_folder(&folder, uid)?;
    for part in components {
        if part.is_empty() || part.contains('/') || *part == "." || *part == ".." {
            return Err(Reason::FolderNotPrivate);
        }
        folder = rustix::fs::openat(
            &folder,
            *part,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| Reason::FolderNotPrivate)?;
        judge_folder(&folder, uid)?;
    }
    Ok(folder)
}

fn judge_folder(folder: &OwnedFd, uid: u32) -> Result<(), Reason> {
    let facts = rustix::fs::fstat(folder).map_err(|_| Reason::Io)?;
    if facts.st_uid != uid || facts.st_mode & 0o022 != 0 {
        return Err(Reason::FolderNotPrivate);
    }
    Ok(())
}

/// A small file of the person, opened by name from `folder`: no link, no wait for a writer, and on the handle a regular file owned by `uid`
/// with ONE link and at most `cap` bytes; read whole.
///
/// # Errors
/// `StagedNotOk` for anything else than such a file, `Io` for a failed read.
pub fn read_person_file(
    folder: &OwnedFd,
    name: &OsStr,
    uid: u32,
    cap: u64,
) -> Result<Vec<u8>, Reason> {
    if name.as_bytes().contains(&b'/') || name.is_empty() {
        return Err(Reason::StagedNotOk);
    }
    let fd = rustix::fs::openat(
        folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Reason::StagedNotOk)?;
    let facts = rustix::fs::fstat(&fd).map_err(|_| Reason::Io)?;
    let regular = facts.st_mode & 0o170_000 == 0o100_000;
    let size = u64::try_from(facts.st_size).unwrap_or(u64::MAX);
    if !regular || facts.st_uid != uid || facts.st_nlink != 1 || size > cap {
        return Err(Reason::StagedNotOk);
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Reason::Io)?;
    if bytes.len() as u64 > cap {
        return Err(Reason::StagedNotOk);
    }
    Ok(bytes)
}
