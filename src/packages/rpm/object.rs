//! Pattern: Strategy - the `rpm` package system ([`Rpm`]): the lines for `rpm` and `dnf`, kept in one object that IS a
//! `fs_core_os::PackageSystem` (the trait is in `system.rs`, the key check and the exit codes in `dnf.rs`).
//!
//! Every package name and path handed to `rpm` comes after `--`, so no name or path is ever read as an option.

use std::path::{Path, PathBuf};

use fs_core_os::{Fingerprint, OsRefusal, PackageSystemName};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_lib_system_program::{Commander, Ended, SystemCommander};

pub(crate) const RPM: &str = "/usr/bin/rpm";
pub(crate) const RPMKEYS: &str = "/usr/bin/rpmkeys";

/// Name and version, one package per line; asked of the system and of a file in the same words.
pub(crate) const NAME_AND_VERSION: &str = "%{NAME}|%{VERSION}\\n";

/// The files of the lock `rpm` holds while it changes the database (the same file through both folders when one links to the other).
const LOCKS: [&str; 2] = ["/usr/lib/sysimage/rpm/.rpm.lock", "/var/lib/rpm/.rpm.lock"];

/// The `rpm` package system of this machine.
///
/// This object asks `rpm` as the person and answers typed plan steps (`PlanStep::Install`, `PlanStep::Remove`); the `dnf` run, with its
/// compiled words and `gpgcheck` on, lives only in the install helper. The rules around it (the file is what the command named, the way
/// back, a commit) are `fs_core_os::Native`'s, so this object never holds a right of its own.
///
/// The caller holds the package lock: two writes for one package at the same time are not guarded here.
pub struct Rpm {
    name: PackageSystemName,
    dir: PathBuf,
    /// `Some`: an install step is built only when the rpm db already trusts this key (it is never imported by a run).
    pub(crate) trusted: Option<Fingerprint>,
    /// Where the system lists the locks it holds (`/proc/locks`) and the lock files of `rpm`; a test gives its own.
    pub(crate) locks: PathBuf,
    pub(crate) lock_files: Vec<PathBuf>,
    pub(crate) commander: Box<dyn Commander>,
    /// The digest of every file this object wrote for `dnf`, by path: read again before the file is asked and before it is installed.
    pub(crate) prepared: crate::packages::rpm::prepared::Prepared,
}

impl std::fmt::Debug for Rpm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rpm")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Rpm {
    /// The object of this system: `dir` is a private folder for the file `rpm` reads (a file that waits for its plan step). It answers
    /// plan steps and starts no root command.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self::with_commander(dir, Box::new(SystemCommander))
    }

    /// [`Rpm::new`] that builds an install step only while the rpm db already trusts `key` (`key-missing` otherwise). No step ever
    /// imports a key: the helper runs `dnf` with an empty `gpgkey` list for every repository and `gpgcheck` on.
    #[must_use]
    pub fn trusting(dir: &Path, key: Fingerprint) -> Self {
        Self::new(dir).with_key(key)
    }

    pub(crate) fn with_commander(dir: &Path, commander: Box<dyn Commander>) -> Self {
        Self {
            name: PackageSystemName::parse("rpm").expect("rpm is a plain name"),
            dir: dir.to_owned(),
            trusted: None,
            locks: PathBuf::from("/proc/locks"),
            lock_files: LOCKS.iter().map(PathBuf::from).collect(),
            commander,
            prepared: crate::packages::rpm::prepared::Prepared::default(),
        }
    }

    pub(crate) fn with_key(mut self, key: Fingerprint) -> Self {
        self.trusted = Some(key);
        self
    }

    /// The list of locks of the system and the lock files of `rpm`, as a test builds them.
    #[cfg(all(test, fs_os_fake))]
    pub(crate) fn locking(mut self, locks: &Path, files: Vec<PathBuf>) -> Self {
        locks.clone_into(&mut self.locks);
        self.lock_files = files;
        self
    }

    pub(crate) fn name_of_system(&self) -> &PackageSystemName {
        &self.name
    }

    /// Asks `rpm` as the person.
    pub(crate) fn ask(&self, args: &[&str]) -> Result<Ended, OsRefusal> {
        self.commander
            .run(RPM, args)
            .map_err(|e| OsRefusal::failed(&e.0))
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The files of the package (`rpm -ql`, as the person).
    pub(crate) fn files_of(&self, name: &PackageName) -> Result<Vec<PathBuf>, OsRefusal> {
        let ended = self.ask(&["-ql", "--", name.as_str()])?;
        crate::packages::rpm::dnf::succeeded("rpm", &ended)?;
        Ok(ended.out.lines().map(PathBuf::from).collect())
    }

    /// The version of the installed rpm called `name` (`0.1.0~rc.6` is read as `0.1.0-rc.6`), if there is one.
    #[must_use]
    pub fn installed_version(&self, name: &PackageName) -> Option<Version> {
        use fs_core_os::{PackageSystem, Presence};
        match self.state(name) {
            Ok(Presence::Present(version)) => Version::parse(version.as_str()).ok(),
            _ => None,
        }
    }

    /// Which installed rpm the file belongs to (`name version-release`); `None` when none does or `rpm` cannot say.
    /// A cross-check, never to be believed over a list of our own.
    #[must_use]
    pub fn owner_of(&self, path: &Path) -> Option<String> {
        let path = std::path::absolute(path).ok()?;
        let args = [
            "-qf",
            "--qf",
            "%{NAME} %{VERSION}-%{RELEASE}\\n",
            "--",
            path.to_str()?,
        ];
        let ended = self.ask(&args).ok()?;
        let text = ended.out.trim();
        (ended.code == Some(0) && !text.is_empty()).then(|| text.to_owned())
    }
}
