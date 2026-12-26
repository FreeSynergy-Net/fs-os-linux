//! Pattern: Strategy - `tar-gz` is a kind of `fs_module_packages_system::PackageSystem`: the system is the user's own tree below `root`. It keeps
//! versions side by side, so it overrides the steps a manager kind leaves to their defaults: `apply`, `kept`, `downgrade`,
//! `settle`. The rules around them (it must have arrived, put back what was switched) are `fs_module_packages_system::Native`'s. It never uses the
//! `RootRun` it is handed: nothing here is elevated.

use std::path::PathBuf;

use fs_module_packages_system::{
    Launch, Order, Origin, OsRefusal, PackageFiles, PackageName, PackageSystem, PackageSystemName,
    PackageWork, Prepared, Presence, RootRun, Version,
};

use super::files::collect;
use super::judge::stray;
use super::ledger::Ledger;
use super::object::{TarGz, told};
use super::remove::{RemoveError, remove};

impl TarGz {
    /// The one older version the ledger names, when its folder is still there. A damaged ledger is an error, never a guess.
    fn kept_versions(&self, name: &str) -> Result<Vec<Version>, OsRefusal> {
        match Ledger::new(&self.root, name).recorded()? {
            Some(Some(version)) if self.dir(name, version).is_dir() => Ok(vec![version]),
            _ => Ok(Vec::new()),
        }
    }

    /// The folder of `version`, which a downgrade needs.
    fn kept_dir(&self, name: &str, version: Version) -> Result<PathBuf, OsRefusal> {
        let dir = self.dir(name, version);
        if dir.is_dir() {
            Ok(dir)
        } else {
            Err(OsRefusal::not_found("previous-version-gone"))
        }
    }
}

impl PackageSystem for TarGz {
    fn name(&self) -> &PackageSystemName {
        Self::name_of_system()
    }

    fn state(&self, name: &PackageName) -> Result<Presence, OsRefusal> {
        self.active(name.as_str())
    }

    /// A tar.gz is not handed to a package manager: nothing can be prepared.
    fn prepare<'a>(
        &'a self,
        _name: &PackageName,
        _bytes: &[u8],
    ) -> Result<Box<dyn Prepared + 'a>, OsRefusal> {
        Err(OsRefusal::unsupported(
            "package.prepare",
            "a tar.gz is unpacked, never handed to a package manager",
        ))
    }

    /// The archive is read while it is unpacked: nothing to look at before.
    fn look(&self, _order: &Order<'_>) -> Result<(), OsRefusal> {
        Ok(())
    }

    /// No package manager runs here.
    fn at_work(&self) -> PackageWork {
        PackageWork::Idle
    }

    fn apply(&self, order: &Order<'_>, _root: RootRun<'_>) -> Result<(), OsRefusal> {
        let staged = order.staged();
        self.unpack_and_switch(
            order.name(),
            order.version(),
            staged.verified().fingerprint().as_str(),
            staged.bytes(),
            order.source(),
            &|| staged.withdrawn(),
        )
    }

    fn remove(&self, name: &PackageName, _root: RootRun<'_>) -> Result<(), OsRefusal> {
        let name = name.as_str();
        remove(&self.root, name, self.running.as_ref()).map_err(|e| match e {
            RemoveError::BadName => OsRefusal::forbidden("bad-name"),
            RemoveError::NotInstalled => OsRefusal::not_found("not-installed"),
            RemoveError::Running => OsRefusal::forbidden("running"),
            RemoveError::Io(text) => OsRefusal::failed(&text),
        })?;
        // The files are gone, so the lists of them go too; a list that stays is told, not swallowed.
        Ledger::new(&self.root, name).forget_lists()
    }

    /// The files of the active version from its list, as real absolute paths in the person's tree. Nothing installed is `NotFound`; a
    /// list that is missing or damaged is `CannotProve`, never an empty list.
    fn files(&self, name: &PackageName) -> Result<PackageFiles, OsRefusal> {
        self.files_of(name)
    }

    /// The signer and the source the list kept at install; `Unknown` where the list keeps none.
    fn origin(&self, name: &PackageName) -> Result<Origin, OsRefusal> {
        self.origin_of(name)
    }

    /// The one safe program the active version offers to start (looked at by its path: a handle-based form is the later fix).
    fn launchable(&self, name: &PackageName) -> Result<Option<Launch>, OsRefusal> {
        self.launch_of(name)
    }

    /// The version the last switch replaced, when its folder is still there: the one older version the ledger names. A damaged
    /// ledger is an error, never a guess.
    fn kept(&self, name: &PackageName) -> Result<Vec<Version>, OsRefusal> {
        self.kept_versions(name.as_str())
    }

    /// A DOWNGRADE: re-checks that the kept tree is still what its list recorded (the same files with the same checksums and
    /// nothing else) before the `current` link moves; a tree that changed is refused, never activated.
    fn downgrade(
        &self,
        name: &PackageName,
        to: &Version,
        _root: RootRun<'_>,
    ) -> Result<(), OsRefusal> {
        let name = name.as_str();
        if !self.kept_versions(name)?.contains(to) {
            return Err(OsRefusal::not_found("version-not-kept"));
        }
        let dir = self.kept_dir(name, *to)?;
        let ledger = Ledger::new(&self.root, name);
        let recorded = ledger
            .previous_list(&to.to_string())
            .ok_or_else(|| OsRefusal::cannot_prove("no-record-of-the-kept-version"))?;
        let found = collect(&dir).map_err(|e| told(&e))?;
        let same = recorded.files.len() == found.len()
            && recorded.files.iter().all(|f| found.contains(f))
            && stray(&dir, &found).is_ok_and(|s| s.is_empty());
        if !same {
            return Err(OsRefusal::forbidden("kept-version-changed"));
        }
        self.point_current(name, &dir).map_err(|e| told(&e))?;
        // the way back goes once: the fact of what was replaced is spent
        ledger.keep(None)
    }

    /// The version is active: only its list is put in order. No folder is ever removed here.
    fn settle(&self, name: &PackageName, version: &Version) -> Result<(), OsRefusal> {
        self.kept_dir(name.as_str(), *version)?;
        Ledger::new(&self.root, name.as_str()).go_back(&version.to_string())
    }
}
