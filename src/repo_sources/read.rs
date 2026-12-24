//! The safe read: the folder is walked and opened as a Place, every file is opened by descriptor from the opened folder, and what is checked
//! is the file that is read.
//!
//! Pattern: Gate (every check is made on the descriptor that is then read).

use std::fs::File;
use std::io::Read as _;
use std::os::fd::OwnedFd;

use fs_kernel_os::{Anchor, OsRefusal};
use rustix::fs::{Dir, Mode, OFlags};

use super::facts::{DnfSources, Ignored, Limits, Notice};
use super::parse::parse;

/// Reads the repo files of `place` with the default limits (root-owned files only).
///
/// # Errors
/// The folder itself cannot be used: a link or a level that is not root's or is writable by others on its way, missing, no right. Nothing is known, the caller keeps what it had.
pub fn read_dnf_sources(place: &Anchor) -> Result<DnfSources, OsRefusal> {
    read_dnf_sources_with(place, Limits::default())
}

/// Reads the repo files of `place` with `limits`.
///
/// # Errors
/// The folder itself cannot be used (see [`read_dnf_sources`]); `limits.owner` is also the one non-root owner a level of the way may have.
pub fn read_dnf_sources_with(place: &Anchor, limits: Limits) -> Result<DnfSources, OsRefusal> {
    let walked = folder_is_root_only(place.path(), limits.owner)?;
    let folder = rustix::fs::open(
        place.path(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| OsRefusal::cannot_prove("the folder of the repository files cannot be opened"))?;
    // One look: the folder that was opened is the folder that was walked (a swap between the walk and the open is refused).
    same_folder(walked, &folder)?;
    let mut names = Vec::new();
    let mut skipped = Vec::new();
    let listing = Dir::read_from(&folder).map_err(|_| {
        OsRefusal::cannot_prove("the folder of the repository files cannot be listed")
    })?;
    for entry in listing.flatten() {
        let name = entry.file_name().to_bytes();
        if name.ends_with(b".repo") && !name.starts_with(b".") {
            match std::str::from_utf8(name) {
                Ok(text) => names.push(text.to_owned()),
                // Never skipped silently (A4 M1): the file exists, dnf would read it, this reader says it did not.
                Err(_) => skipped.push(Notice {
                    file: String::from_utf8_lossy(name).into_owned(),
                    why: Ignored::NameNotUtf8,
                }),
            }
        }
    }
    names.sort();
    let mut found = DnfSources {
        notices: skipped,
        ..DnfSources::default()
    };
    for (index, name) in names.iter().enumerate() {
        if index >= limits.max_files {
            found.notices.push(Notice {
                file: name.clone(),
                why: Ignored::TooManyFiles,
            });
            break;
        }
        match read_one(&folder, name, limits) {
            Ok(text) => parse(name, &text, &mut found),
            Err(why) => found.notices.push(Notice {
                file: name.clone(),
                why,
            }),
        }
    }
    Ok(found)
}

/// Every level of the folder, from the root, is a real folder (no link), owned by root or the one allowed owner, and not writable by group or
/// others: a root file in a folder somebody else can change is no root file (A4). The same walk as the kernel's proof of a system tool; the
/// kernel does not offer it as a function yet (card).
fn folder_is_root_only(path: &std::path::Path, owner: u32) -> Result<(u64, u64), OsRefusal> {
    use std::os::unix::fs::MetadataExt as _;
    let mut level = std::path::PathBuf::new();
    let mut last = None;
    for part in path.components() {
        level.push(part);
        let meta = std::fs::symlink_metadata(&level)
            .map_err(|_| OsRefusal::cannot_prove("a level of the folder cannot be looked at"))?;
        if meta.file_type().is_symlink() {
            return Err(OsRefusal::forbidden("a link lies on the way to the folder"));
        }
        if meta.uid() != 0 && meta.uid() != owner {
            return Err(OsRefusal::forbidden(
                "a level of the folder is not owned by root",
            ));
        }
        if meta.mode() & 0o022 != 0 {
            return Err(OsRefusal::forbidden(
                "a level of the folder is writable by others",
            ));
        }
        last = Some((meta.dev(), meta.ino()));
    }
    last.ok_or_else(|| OsRefusal::cannot_prove("the folder has no levels"))
}

/// The opened folder is the one the walk read (device and inode of the descriptor).
pub(super) fn same_folder(walked: (u64, u64), folder: &OwnedFd) -> Result<(), OsRefusal> {
    let meta = rustix::fs::fstat(folder)
        .map_err(|_| OsRefusal::cannot_prove("the opened folder cannot be looked at"))?;
    if (meta.st_dev, meta.st_ino) == walked {
        Ok(())
    } else {
        Err(OsRefusal::forbidden(
            "the folder changed between the walk and the open",
        ))
    }
}

/// One file by descriptor: opened from the folder with `O_NOFOLLOW` (and `O_NONBLOCK`, so a pipe never blocks the read), every fact from the
/// descriptor.
fn read_one(folder: &OwnedFd, name: &str, limits: Limits) -> Result<String, Ignored> {
    use std::os::unix::fs::MetadataExt as _;
    let fd = rustix::fs::openat(
        folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| {
        if e == rustix::io::Errno::LOOP {
            Ignored::Link
        } else {
            Ignored::Unreadable
        }
    })?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| Ignored::Unreadable)?;
    if !meta.is_file() {
        return Err(Ignored::NotARegularFile);
    }
    if meta.uid() != limits.owner {
        return Err(Ignored::WrongOwner);
    }
    if meta.mode() & 0o022 != 0 {
        return Err(Ignored::WritableByOthers);
    }
    if meta.len() > limits.max_file_bytes {
        return Err(Ignored::TooBig);
    }
    // The size can grow after the look: the read itself is bounded too.
    let mut bytes = Vec::new();
    file.take(limits.max_file_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Ignored::Unreadable)?;
    if bytes.len() as u64 > limits.max_file_bytes {
        return Err(Ignored::TooBig);
    }
    String::from_utf8(bytes).map_err(|_| Ignored::Unreadable)
}
