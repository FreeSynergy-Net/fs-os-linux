//! The process query of Linux: does a process of this person run one of the files of a package.
//!
//! Pattern: Strategy - [`ProcessQuery`] is the Linux answer of `ProcessesPart::running` (the contract has no default body). It reads
//! `/proc` and nothing else: only processes of the host's own OS user, never a command line or an environment, a compiled ceiling of
//! entries looked at. A file is compared by name (with the ` (deleted)` suffix of a replaced file stripped) AND by device and inode, so a
//! package file that is a link is found when the process runs its target. An entry that cannot be read is skipped; when nothing matched
//! and an entry was skipped, the ceiling was reached or the list is empty, the answer is `Unknown`, never `No`.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use fs_os_contract::{PackageFiles, ProcessesPart, Running};

/// The most `/proc` entries one query looks at. A code floor, never a setting: more entries answer `Unknown` unless a process matched.
pub const MAX_ENTRIES: usize = 65_536;

/// The Linux process query over a `/proc` folder.
#[derive(Clone, Debug)]
pub struct ProcessQuery {
    proc: PathBuf,
    ceiling: usize,
}

impl Default for ProcessQuery {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessQuery {
    /// The query over `/proc` with the compiled ceiling.
    #[must_use]
    pub fn new() -> Self {
        Self {
            proc: PathBuf::from("/proc"),
            ceiling: MAX_ENTRIES,
        }
    }

    #[cfg(test)]
    fn at(proc: &Path, ceiling: usize) -> Self {
        Self {
            proc: proc.to_owned(),
            ceiling,
        }
    }
}

/// The name of a program file as `/proc/<pid>/exe` says it, without the ` (deleted)` of a file replaced since the start (the very case
/// the query exists for: an updated package whose old program still runs).
fn without_deleted(exe: &Path) -> PathBuf {
    exe.as_os_str()
        .as_bytes()
        .strip_suffix(b" (deleted)")
        .map_or_else(
            || exe.to_path_buf(),
            |name| PathBuf::from(OsString::from_vec(name.to_vec())),
        )
}

/// What one process says: runs one of the files, runs none, or cannot be looked at.
enum Look {
    Runs,
    Idle,
    Blind,
}

fn look(pid_dir: &Path, files: &[PathBuf], identities: &[(u64, u64)]) -> Look {
    let exe_path = pid_dir.join("exe");
    match fs::read_link(&exe_path) {
        Ok(exe) => {
            if files.contains(&without_deleted(&exe)) {
                return Look::Runs;
            }
            // the running image itself (the link is followed): a replaced file keeps its old identity until the process ends
            match fs::metadata(&exe_path) {
                Ok(meta) if identities.contains(&(meta.dev(), meta.ino())) => Look::Runs,
                _ => Look::Idle,
            }
        }
        // gone in the meantime, or a kernel thread: it runs no program file
        Err(e) if e.kind() == io::ErrorKind::NotFound => Look::Idle,
        Err(_) => Look::Blind,
    }
}

impl ProcessesPart for ProcessQuery {
    fn running(&self, files: &PackageFiles) -> Running {
        // an empty list is never "nothing runs"
        if files.paths().is_empty() {
            return Running::Unknown;
        }
        let Ok(own) = fs::metadata(self.proc.join("self")).map(|meta| meta.uid()) else {
            return Running::Unknown;
        };
        let Ok(entries) = fs::read_dir(&self.proc) else {
            return Running::Unknown;
        };
        let identities: Vec<(u64, u64)> = files
            .paths()
            .iter()
            .filter_map(|file| fs::metadata(file).ok())
            .map(|meta| (meta.dev(), meta.ino()))
            .collect();
        let (mut looked, mut doubt) = (0_usize, false);
        for entry in entries.flatten() {
            let is_pid = entry
                .file_name()
                .to_str()
                .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()));
            if !is_pid {
                continue;
            }
            if looked >= self.ceiling {
                doubt = true;
                break;
            }
            looked += 1;
            let dir = entry.path();
            // only processes of the host's own OS user; one that cannot be looked at, or is gone, is not asked further
            match fs::metadata(&dir) {
                Ok(meta) if meta.uid() == own => {}
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => {
                    doubt = true;
                    continue;
                }
            }
            match look(&dir, files.paths(), &identities) {
                Look::Runs => return Running::Yes,
                Look::Idle => {}
                Look::Blind => doubt = true,
            }
        }
        if doubt { Running::Unknown } else { Running::No }
    }
}

#[cfg(test)]
mod tests;
