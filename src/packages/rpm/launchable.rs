//! Pattern: Specification - the program a package ships to be started: the file `<bin dir>/<package name>` among the package's own files, and
//! only when it is safe to start as the person: a REGULAR file (not a link), owned by the owner the system trusts (root), executable, and
//! writable by nobody but its owner.

use std::path::{Path, PathBuf};

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::Launch;

/// Is `path` safe to start as another user than its owner: regular, executable, `owner` owns it, and neither group nor others write it.
#[cfg(unix)]
fn safe(path: &Path, owner: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let mode = meta.mode();
    meta.is_file() && meta.uid() == owner && mode & 0o111 != 0 && mode & 0o022 == 0
}

/// Where the owner and the mode bits of a file cannot be read (Windows) nothing is safe to start: the answer is "no launchable", never a guess.
#[cfg(not(unix))]
fn safe(_path: &Path, _owner: u32) -> bool {
    false
}

/// The launch of package `name` among `files` (the output of `rpm -ql`), `None` when there is no file of that name in one of the `bin`
/// folders or the file is not safe. `owner` is the user that must own it (root, 0; a test names its own).
#[must_use]
pub(crate) fn find(
    name: &PackageName,
    files: &[PathBuf],
    bin: &[&Path],
    owner: u32,
) -> Option<Launch> {
    bin.iter()
        .map(|dir| dir.join(name.as_str()))
        .find(|wanted| files.contains(wanted) && safe(wanted, owner))
        .and_then(|path| Launch::of(&path))
}
