//! Pattern: Facade over the ledger - what the kind says about an installed package from the list of files it keeps: the files, where
//! the package came from. Nothing is asked of the disk beyond the folder of the active version; where the ledger does not say, the
//! answer is a refusal or [`Origin::Unknown`], never an empty list that would read as "nothing installed".
//! Written with AI help (Claude Sonnet 5.5).

use std::path::{Path, PathBuf};

use fs_core_os::{
    Fingerprint, InstallScope, Origin, OsRefusal, PackageFiles, Presence, RepoId, SignatureClaim,
};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};

use crate::packages::tar_gz::files::within;
use crate::packages::tar_gz::manifest::{Manifest, ManifestStore};
use crate::packages::tar_gz::object::TarGz;

/// Every path of `list` below `dir`. One path that is absolute or has any part but a normal name (`..`, `.`, an empty part, a root or
/// drive) makes the whole ledger damaged: the list is the person's own file and is never trusted to name a place outside the folder.
pub(crate) fn paths_of(dir: &Path, list: &Manifest) -> Result<Vec<PathBuf>, OsRefusal> {
    list.files
        .iter()
        .map(|f| within(dir, &f.path).ok_or_else(|| OsRefusal::cannot_prove("ledger-damaged")))
        .collect()
}

impl TarGz {
    /// The version the `current` link names.
    ///
    /// # Errors
    /// `NotFound`: nothing is installed. `CannotProve`: the link points somewhere that is no version of this package.
    pub(crate) fn active_version(&self, name: &str) -> Result<Version, OsRefusal> {
        if matches!(self.active(name)?, Presence::Absent) {
            return Err(OsRefusal::not_found("not-installed"));
        }
        self.replaces(name)
            .flatten()
            .ok_or_else(|| OsRefusal::cannot_prove("active-version-unclear"))
    }

    /// The list of files of `version`; `None`: none is kept for that version (an installation older than the list, or a list of
    /// another version).
    ///
    /// # Errors
    /// `CannotProve`: the list exists and cannot be read.
    pub(crate) fn list_of(
        &self,
        name: &str,
        version: &Version,
    ) -> Result<Option<Manifest>, OsRefusal> {
        match ManifestStore::new(&self.root).load(name) {
            Ok(list) => Ok(list.filter(|m| m.name == name && m.version == version.to_string())),
            Err(_) => Err(OsRefusal::cannot_prove("ledger-damaged")),
        }
    }

    /// The real absolute paths of the files of the active version.
    pub(crate) fn files_of(&self, name: &PackageName) -> Result<PackageFiles, OsRefusal> {
        let version = self.active_version(name.as_str())?;
        let list = self
            .list_of(name.as_str(), &version)?
            .ok_or_else(|| OsRefusal::cannot_prove("no-list-of-the-active-version"))?;
        let dir = self.dir(name.as_str(), &version);
        if !dir.is_dir() {
            return Err(OsRefusal::cannot_prove("version-folder-gone"));
        }
        if list.files.is_empty() {
            return Err(OsRefusal::cannot_prove("the list holds no file"));
        }
        PackageFiles::new(paths_of(&dir, &list)?, InstallScope::ThisUser)
    }

    /// The signer in the list is a RECORD of what vouched at install, not a proof: the list is a file of the person's own tree and
    /// the same user can write it, so a consumer must not trust it beyond the claim.
    ///
    /// A record, not a proof: the signer in the list is the claim of the verifying side at install time (nothing here checks a signature),
    /// so no decision may rest on `Origin::signed_by` of this answer.
    ///
    /// What the list says of how the package arrived: the fingerprint that vouched for the file at install and the source address
    /// as a hint. Nothing is invented: no list, a list made afterwards, or a signer that is no fingerprint is [`Origin::Unknown`].
    pub(crate) fn origin_of(&self, name: &PackageName) -> Result<Origin, OsRefusal> {
        let version = match self.active_version(name.as_str()) {
            Ok(version) => version,
            Err(e) if e.kind() == fs_core_os::OsRefusalKind::NotFound => {
                return Ok(Origin::Unknown);
            }
            Err(e) => return Err(e),
        };
        let Some(list) = self.list_of(name.as_str(), &version)? else {
            return Ok(Origin::Unknown);
        };
        let signature =
            Fingerprint::parse(&list.signer.to_ascii_lowercase()).map(SignatureClaim::Fingerprint);
        let Some(signature) = signature else {
            return Ok(Origin::Unknown);
        };
        Ok(Origin::Known {
            signatures: vec![signature],
            repo: RepoId::parse(&list.source),
        })
    }
}
