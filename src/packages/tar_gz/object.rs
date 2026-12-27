//! Pattern: Strategy (the way of installing a `tar.gz`); see [`TarGz`]. The object and the places of its tree: where a version lives,
//! where the `current` link points, what the link says is there.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fs_core_os::{OsRefusal as Refusal, PackageSystemName, Presence};
use fs_core_value::Version;

use super::ledger::Replaced;
use super::platform;
use super::remove::RunningCheck;

/// The `tar.gz` object of the tree under `root`.
///
/// Layout: `root/packages/<name>/<version>/` holds the files, `root/current/<name>` is a symlink to the active
/// version. Switching is one atomic rename of a new symlink; old versions stay for the way back. An archive is
/// unpacked into a fresh sibling directory and renamed into place, so a version that is installed is never
/// touched again. Only plain files and directories are accepted: symlink and hard-link entries are refused.
///
/// The caller holds the package lock: two writes for one package at the same time are not guarded here.
pub struct TarGz {
    pub(crate) root: PathBuf,
    pub(crate) running: Box<dyn RunningCheck>,
}

impl std::fmt::Debug for TarGz {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TarGz")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

/// A cancel is told apart from a failure.
pub(crate) fn told(error: &io::Error) -> Refusal {
    if error.kind() == io::ErrorKind::Interrupted {
        Refusal::cancelled()
    } else {
        Refusal::failed(&error.to_string())
    }
}

impl TarGz {
    /// The object for the tree under `root`; `running` says whether a program may be taken away.
    #[must_use]
    pub fn new(root: &Path, running: Box<dyn RunningCheck>) -> Self {
        // Absolute, so the `current` links do not depend on the working directory.
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_owned());
        Self { root, running }
    }

    /// The name of this package system.
    pub(crate) fn name_of_system() -> &'static PackageSystemName {
        static NAME: OnceLock<PackageSystemName> = OnceLock::new();
        NAME.get_or_init(|| PackageSystemName::parse("tar-gz").expect("tar-gz is a plain name"))
    }

    /// The folder of `version` of the package `name`.
    pub(crate) fn dir(&self, name: &str, version: &Version) -> PathBuf {
        self.root
            .join("packages")
            .join(name)
            .join(version.to_string())
    }

    /// The `current` link of the package `name`.
    fn link(&self, name: &str) -> PathBuf {
        self.root.join("current").join(name)
    }

    /// What a switch of the link would replace now; `None`: that cannot be said (the link points elsewhere or cannot be read).
    pub(crate) fn replaces(&self, name: &str) -> Option<Replaced> {
        match fs::read_link(self.link(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(None),
            Err(_) => None,
            Ok(target) => {
                let version = target
                    .file_name()?
                    .to_str()
                    .and_then(|text| Version::parse(text).ok())?;
                (target == self.dir(name, &version)).then_some(Some(version))
            }
        }
    }

    /// What the `current` link says is there.
    ///
    /// # Errors
    /// The refusal for a link that cannot be read.
    pub(crate) fn active(&self, name: &str) -> Result<Presence, Refusal> {
        match fs::read_link(self.link(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Presence::Absent),
            Err(error) => Err(told(&error)),
            Ok(_) => Ok(self
                .replaces(name)
                .flatten()
                .map_or(Presence::Unknown, |version| {
                    Presence::present(&version.to_string())
                })),
        }
    }

    /// Moves the `current` link of `name` to `target`: a new link beside, renamed over the old one.
    pub(crate) fn point_current(&self, name: &str, target: &Path) -> io::Result<()> {
        let current = self.root.join("current");
        fs::create_dir_all(&current)?;
        let beside = current.join(format!(".{name}.new.{}", std::process::id()));
        let _ = fs::remove_file(&beside);
        platform::symlink(target, &beside)?;
        fs::rename(&beside, self.link(name))
    }
}
