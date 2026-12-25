//! Pattern: Adapter - the disk writing of the kind. The entries that `fs_format_targz::read` hands out (clean relative paths, folders
//! and regular files, nothing else) become folders and files below one install folder. The rules of the disk are HERE and never the
//! archive's: a folder gets the default of the system, a file `755` when the archive says it can be run and `644` otherwise, no path
//! leaves the install folder, an existing path is never written over.

use std::fs;
use std::io;
use std::path::{Component, Path};

use fs_format_targz::{CANCELLED, Kind, Limits, Refusal, read};

use super::platform;

/// `Err(Interrupted)` once the offer was taken back.
pub(crate) fn stopped(stop: &dyn Fn() -> bool) -> io::Result<()> {
    if stop() {
        Err(io::Error::new(io::ErrorKind::Interrupted, CANCELLED))
    } else {
        Ok(())
    }
}

/// True when every part of `relative` is a plain name: nothing that climbs up, nothing absolute.
fn stays_inside(relative: &Path) -> bool {
    relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
}

/// The refusal of the archive as the error of the disk step: a cancel stays a cancel.
fn told(refusal: &Refusal) -> io::Error {
    match refusal {
        Refusal::Cancelled => io::Error::new(io::ErrorKind::Interrupted, CANCELLED),
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

/// Unpacks the archive `bytes` of the package `name` into `destination`, creating it. `stop` is asked between the entries. The first
/// refused entry ends the work; what was written until then is left for the caller to take away (it unpacks beside the target).
///
/// # Errors
/// `io::Error`: `Interrupted` when `stop` said so, `InvalidData` with the word of the refusal when the archive is refused, or the error of
/// the disk.
pub(crate) fn unpack_into(
    bytes: &[u8],
    name: &str,
    destination: &Path,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    read(
        bytes,
        name,
        Limits::default(),
        stop,
        &mut |relative, kind, body| {
            if !stays_inside(relative) {
                return Err(Refusal::LeavesDirectory);
            }
            let target = destination.join(relative);
            let written = match kind {
                Kind::Folder => fs::create_dir_all(&target),
                Kind::File { runnable } => write_file(&target, runnable, body),
            };
            written.map_err(|error| Refusal::Broken(error.to_string()))
        },
    )
    .map_err(|refusal| told(&refusal))
}

/// Writes one file: its folders first, the content, then the mode of this kind. The file must not exist yet (a link or a file that is
/// already there is never written through).
fn write_file(target: &Path, runnable: bool, body: &mut dyn io::Read) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    io::copy(body, &mut file)?;
    drop(file);
    platform::file_mode(target, runnable)
}
