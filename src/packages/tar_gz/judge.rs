//! Pattern: Specification (is a listed file still as it was: content, type, permission bits, readable; and which files in the folder are
//! strangers).

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use super::files::{hash_file, mode_of, relative_text};
use super::manifest::FileRecord;
use super::verify::Verdict;

/// What one listed file is now: gone, unreadable, no longer a regular file, other content, other permission bits, or as listed. The
/// content comes first (a changed file is changed whatever its mode), then the type and the mode.
pub(crate) fn judge(path: &Path, record: &FileRecord) -> Verdict {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Verdict::Missing,
        Err(_) => return Verdict::Unreadable,
    };
    if !meta.is_file() {
        return Verdict::Type;
    }
    match hash_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Verdict::Missing,
        Err(_) => Verdict::Unreadable,
        Ok(hash) if hash != record.hash => Verdict::Changed,
        Ok(_) => {
            let mode = mode_of(&meta);
            // a listed mode of 0 means "the system has none" (not Unix); setuid, setgid and sticky are never allowed
            if (record.mode != 0 && mode != record.mode) || mode & 0o7000 != 0 {
                Verdict::Mode
            } else {
                Verdict::Intact
            }
        }
    }
}

/// Walks `directory` and collects what is not one of the `listed` regular files into `out`.
fn walk(
    base: &Path,
    directory: &Path,
    listed: &HashSet<&str>,
    out: &mut Vec<String>,
) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            walk(base, &path, listed, out)?;
            continue;
        }
        let relative = relative_text(base, &path)?;
        if !(meta.is_file() && listed.contains(relative.as_str())) {
            out.push(relative);
        }
    }
    Ok(())
}

/// Everything in `directory` that is not one of the `listed` regular files: other files, links, special files (a folder is no stranger).
///
/// # Errors
/// `io::Error` when the folder cannot be read.
pub(crate) fn stray(directory: &Path, listed: &[FileRecord]) -> io::Result<Vec<String>> {
    let known: HashSet<&str> = listed.iter().map(|file| file.path.as_str()).collect();
    let mut out = Vec::new();
    walk(directory, directory, &known, &mut out)?;
    out.sort();
    Ok(out)
}
