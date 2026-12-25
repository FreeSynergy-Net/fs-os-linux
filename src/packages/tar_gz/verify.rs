//! Pattern: Specification - the check of the installations of this kind against their lists ([`verify`]). There is no list made
//! afterwards: a package that is active without a list for its active version is refused, not repaired (the ruling of 24.12.2026).

use std::fs;
use std::path::Path;

use super::files::package_dir;
use super::judge::{judge, stray};
use super::manifest::{Manifest, ManifestStore};

/// What a file is now, against the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Same checksum.
    Intact,
    /// Another checksum: the file was changed after the install.
    Changed,
    /// The file is gone.
    Missing,
    /// The content is the same but the permission bits are not (or a setuid, setgid or sticky bit is set).
    Mode,
    /// It is no longer a regular file (a link, a folder).
    Type,
    /// It is there but cannot be read.
    Unreadable,
}

/// The check of one package.
#[derive(Debug)]
pub struct Report {
    /// The list that was checked.
    pub manifest: Manifest,
    /// Each file with its verdict, in the order of the list.
    pub files: Vec<(String, Verdict)>,
    /// Files in the package folder that are not in the list (strangers: added after the install). Not an error, a warning.
    pub extra: Vec<String>,
}

impl Report {
    /// Every listed file is as it was: same content, same mode, a regular file, readable. Strangers (`extra`) do not count here.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.files
            .iter()
            .all(|(_, verdict)| *verdict == Verdict::Intact)
    }
}

/// The packages the `current` links name, with the version each one points to, sorted.
fn current_versions(root: &Path) -> Vec<(String, String)> {
    let Ok(directory) = fs::read_dir(root.join("current")) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = directory
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let target = fs::read_link(entry.path()).ok()?;
            let version = target.file_name()?.to_str()?.to_owned();
            (!name.starts_with('.')).then_some((name, version))
        })
        .collect();
    out.sort();
    out
}

/// Refuses a package that is active without a list of its files for the active version: it is not repaired.
fn require_list(root: &Path, store: &ManifestStore, only: Option<&str>) -> Result<(), String> {
    for (name, version) in current_versions(root) {
        if only.is_some_and(|wanted| wanted != name) {
            continue;
        }
        let listed = store
            .load(&name)
            .map_err(|error| format!("{name}: {error:?}"))?;
        if listed.is_none_or(|manifest| manifest.version != version) {
            return Err(format!(
                "{name} {version} has no list of its files: it is refused, not repaired (install it again)"
            ));
        }
    }
    Ok(())
}

/// Checks the installations of this kind against their lists (`only` = one package). A package that is active without a list for its
/// active version is refused. Only what the install put there is checked.
///
/// # Errors
/// A sentence when a list cannot be read, a package has none, or `only` names a package that is not installed here.
pub fn verify(root: &Path, only: Option<&str>) -> Result<Vec<Report>, String> {
    let store = ManifestStore::new(root);
    require_list(root, &store, only)?;
    let mut reports = Vec::new();
    for name in store.names().map_err(|error| format!("{error:?}"))? {
        if only.is_some_and(|wanted| wanted != name) {
            continue;
        }
        let Some(manifest) = store
            .load(&name)
            .map_err(|error| format!("{name}: {error:?}"))?
        else {
            continue;
        };
        let directory = package_dir(root, &manifest.name, &manifest.version);
        let files = manifest
            .files
            .iter()
            .map(|file| (file.path.clone(), judge(&directory.join(&file.path), file)))
            .collect();
        reports.push(Report {
            files,
            extra: stray(&directory, &manifest.files).unwrap_or_default(),
            manifest,
        });
    }
    if let Some(wanted) = only.filter(|_| reports.is_empty()) {
        return Err(format!("{wanted} is not installed by this store"));
    }
    Ok(reports)
}
