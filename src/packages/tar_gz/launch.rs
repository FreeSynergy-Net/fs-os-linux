//! Pattern: Specification - the program a package offers to be started: ONE regular file directly in the `bin` folder of the active
//! version, the one named like the package, or else the only runnable one there. It must be safe to start as the person: a real file
//! (no link on the way), inside the package's own versioned folder, owned by the person, runnable, writable by nobody but the owner.
//! Written with AI help (Claude Sonnet 5.5).

use std::path::{Path, PathBuf};

use fs_core_os::{Launch, OsRefusal, OsRefusalKind};
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::tar_gz::facts::paths_of;
use crate::packages::tar_gz::files::plain_relative;
use crate::packages::tar_gz::manifest::FileRecord;
use crate::packages::tar_gz::object::TarGz;

/// The folder of the programs inside a package.
const BIN: &str = "bin";

/// The relative path of the one program the list offers; `None` when there is none or it is ambiguous.
fn candidate<'a>(name: &str, files: &'a [FileRecord]) -> Option<&'a str> {
    let runnable: Vec<&str> = files
        .iter()
        .filter(|f| f.mode & 0o111 != 0 && plain_relative(&f.path))
        .filter_map(|f| {
            let (folder, file) = f.path.split_once('/')?;
            (folder == BIN && !file.is_empty() && !file.contains('/')).then_some(f.path.as_str())
        })
        .collect();
    let named = format!("{BIN}/{name}");
    match runnable.as_slice() {
        [one] => Some(*one),
        many => many.iter().copied().find(|path| *path == named),
    }
}

/// Is `path` (below `dir`) safe to start as the person `owner`: a regular file, not a link, owned by the person, runnable by its owner, not
/// writable by group or others, and really inside `dir` once every link on the way is resolved.
#[cfg(unix)]
fn safe(dir: &Path, rel: &str, path: &Path, owner: u32) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let Ok(folder) = std::fs::canonicalize(dir) else {
        return false;
    };
    let mode = meta.mode();
    meta.is_file()
        && meta.uid() == owner
        && mode & 0o100 != 0
        && mode & 0o022 == 0
        && std::fs::canonicalize(path).is_ok_and(|found| found == folder.join(rel))
}

/// Where the owner and the mode bits of a file cannot be read (Windows) nothing is safe to start: no launchable, never a guess.
#[cfg(not(unix))]
fn safe(_dir: &Path, _rel: &str, _path: &Path, _owner: u32) -> bool {
    false
}

/// The person: the effective user of this process (Windows has none: [`safe`] says no there).
#[cfg(unix)]
fn person() -> u32 {
    rustix::process::geteuid().as_raw()
}

#[cfg(not(unix))]
fn person() -> u32 {
    0
}

impl TarGz {
    /// The program of the active version, if the list offers one and it is safe.
    ///
    /// The window: the check looks at the file by its path and the starter runs it by its path later. Those are two looks, and a process
    /// of the same user can swap the file between them (inside the limit the person's own tree has anyway); a form that keeps the
    /// opened handle is the later fix.
    ///
    /// A damaged list, or one that names a path outside the folder, is a refusal; nothing installed, no list, no runnable file or an
    /// unsafe one is `None`.
    pub(crate) fn launch_of(&self, name: &PackageName) -> Result<Option<Launch>, OsRefusal> {
        let version = match self.active_version(name.as_str()) {
            Ok(version) => version,
            Err(e) if e.kind() == OsRefusalKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some(list) = self.list_of(name.as_str(), &version)? else {
            return Ok(None);
        };
        let dir = self.dir(name.as_str(), &version);
        // every path of the list must stay below the folder, else the ledger is damaged (same word as `files`)
        paths_of(&dir, &list)?;
        let Some(rel) = candidate(name.as_str(), &list.files) else {
            return Ok(None);
        };
        // the versioned folder itself must be the folder of the tree, not a link to elsewhere
        let own = std::fs::canonicalize(&self.root)
            .and_then(|root| {
                let wanted = root
                    .join("packages")
                    .join(name.as_str())
                    .join(version.to_string());
                std::fs::canonicalize(&dir).map(|real| real == wanted)
            })
            .unwrap_or(false);
        if !own {
            return Ok(None);
        }
        let path: PathBuf = dir.join(rel);
        Ok(safe(&dir, rel, &path, person())
            .then(|| Launch::of(&path))
            .flatten())
    }
}

#[cfg(all(test, unix))]
#[path = "launch_tests.rs"]
mod tests;
