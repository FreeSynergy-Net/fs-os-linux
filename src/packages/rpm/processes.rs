//! Pattern: Specification - whether a program of a package runs now: a process whose executable is one of the files of the package.
//!
//! A process is looked at in two ways: its executable (`<pid>/exe`, readable for the person's own processes) and, when that cannot be
//! read, the first word of its command line (`<pid>/cmdline`, readable for other users too). A process that can be read neither way
//! makes the answer unknown, never no. A program started by an interpreter shows the interpreter as its executable and is not matched
//! (fine for our Rust programs). The folder of the processes is given, so a test builds its own.

use std::fs;
use std::path::{Path, PathBuf};

use fs_kernel_os::Running;

/// What one process says about itself.
enum Look {
    /// Its executable, as the system writes it (` (deleted)` behind a file replaced since the start is not part of the name).
    Exe(PathBuf),
    /// The first word of its command line; `None`: it has none (a kernel thread runs no file).
    Word(Option<String>),
    /// Neither could be read, and the process is still there.
    Blind,
}

fn look(pid: &Path) -> Option<Look> {
    if let Ok(target) = fs::read_link(pid.join("exe")) {
        let text = target.to_string_lossy();
        return Some(Look::Exe(PathBuf::from(
            text.strip_suffix(" (deleted)").unwrap_or(&text),
        )));
    }
    match fs::read(pid.join("cmdline")) {
        Ok(bytes) => {
            let first = bytes.split(|b| *b == 0).next().unwrap_or_default();
            let word = String::from_utf8_lossy(first).into_owned();
            Some(Look::Word((!word.is_empty()).then_some(word)))
        }
        // gone in the meantime: nothing to look at; still there but closed: blind
        Err(_) => pid.exists().then_some(Look::Blind),
    }
}

/// Does the first word of a command line name one of the files: the full path, or a bare name as a shell finds it on the PATH.
fn names(word: &str, files: &[PathBuf]) -> bool {
    files.iter().any(|file| {
        file == Path::new(word)
            || (!word.contains('/') && file.file_name().is_some_and(|n| n == word))
    })
}

/// `Yes` when one process runs one of `files`; `No` only when every process was looked into and none does; `Unknown` when one could
/// not be looked into (and no other said yes), when the processes cannot be listed at all, or when the package has no file to compare
/// (an empty list is never "nothing runs").
#[must_use]
pub(crate) fn running(files: &[PathBuf], proc: &Path) -> Running {
    let Ok(entries) = fs::read_dir(proc) else {
        return Running::Unknown;
    };
    if files.is_empty() {
        return Running::Unknown;
    }
    let mut blind = false;
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        match look(&entry.path()) {
            Some(Look::Exe(exe)) if files.contains(&exe) => return Running::Yes,
            Some(Look::Word(Some(word))) if names(&word, files) => return Running::Yes,
            Some(Look::Blind) => blind = true,
            _ => {}
        }
    }
    if blind { Running::Unknown } else { Running::No }
}
