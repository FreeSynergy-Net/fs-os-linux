//! Pattern: Facade (`owner`): which of our packages a path belongs to, from the store's own lists, with the level of proof.

use std::fs;
use std::path::Path;

use super::files::package_dir;
use super::judge::judge;
use super::manifest::{FileRecord, Manifest, ManifestStore};
use super::verify::Verdict;

/// The package a path belongs to, according to our own lists.
#[derive(Debug)]
pub struct Owner {
    /// The list (package, version, source, signer).
    pub manifest: Manifest,
    /// The file entry.
    pub file: FileRecord,
    /// What the file is now.
    pub verdict: Verdict,
}

impl Owner {
    /// The level of proof, in words: recorded at install, changed, missing.
    #[must_use]
    pub fn proof(&self) -> &'static str {
        match self.verdict {
            Verdict::Changed => "changed since it was listed",
            Verdict::Missing => "listed, but the file is gone",
            Verdict::Mode => "the permission bits changed since it was listed",
            Verdict::Type => "no longer a regular file (a link or a folder is there)",
            Verdict::Unreadable => "listed, but the file cannot be read",
            Verdict::Intact => "recorded by the store when it installed the file",
        }
    }
}

/// Finds which of our packages `path` belongs to (a link into a package counts: `~/.local/bin/fs-x` finds `fs-x`).
/// `None` when it is none of ours.
///
/// # Errors
/// A sentence when a list cannot be read.
pub fn owner(root: &Path, path: &Path) -> Result<Option<Owner>, String> {
    let Ok(target) = fs::canonicalize(path) else {
        return Ok(None);
    };
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let store = ManifestStore::new(&root);
    for name in store.names().map_err(|e| format!("{e:?}"))? {
        let Some(manifest) = store.load(&name).map_err(|e| format!("{name}: {e:?}"))? else {
            continue;
        };
        let dir = package_dir(&root, &manifest.name, &manifest.version);
        let Ok(rel) = target.strip_prefix(&dir) else {
            continue;
        };
        let rel = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if let Some(file) = manifest.files.iter().find(|f| f.path == rel).cloned() {
            let verdict = judge(&target, &file);
            return Ok(Some(Owner {
                manifest,
                file,
                verdict,
            }));
        }
    }
    Ok(None)
}
