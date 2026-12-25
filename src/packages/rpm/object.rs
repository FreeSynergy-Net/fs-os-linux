//! Pattern: Strategy - the `rpm` package system ([`Rpm`]): the lines for `rpm` and `dnf`, kept in one object that IS a
//! `fs_kernel_os::PackageSystem` (the trait is in `system.rs`, the root runs of `dnf` in `dnf.rs`).
//!
//! Every package name and path handed to `rpm` comes after `--`, so no name or path is ever read as an option.

use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
use fs_kernel_os::TrustedProgram;
use fs_kernel_os::{
    Fingerprint, OsRefusal, PackageName, PackageSystemName, Places, RepoId, Running, Version,
};
use fs_kernel_types::contract_name::CheckedName;
use fs_lib_system_program::{Commander, Ended, SystemCommander};

use crate::packages::rpm::processes;

pub(crate) const RPM: &str = "/usr/bin/rpm";
/// The REAL file of `dnf` (`/usr/bin/dnf` is a link to it, and the proof of a system tool refuses links): on the closed list of the
/// elevatable tools of this family (`crate::tools::elevatable`).
pub(crate) const DNF: &str = "/usr/bin/dnf5";
pub(crate) const RPMKEYS: &str = "/usr/bin/rpmkeys";

/// Name and version, one package per line; asked of the system and of a file in the same words.
pub(crate) const NAME_AND_VERSION: &str = "%{NAME}|%{VERSION}\\n";

/// The files of the lock `rpm` holds while it changes the database (the same file through both folders when one links to the other).
const LOCKS: [&str; 2] = ["/usr/lib/sysimage/rpm/.rpm.lock", "/var/lib/rpm/.rpm.lock"];

/// The `rpm` package system of this machine.
///
/// `dnf` works in one transaction on the system; there is no tree of our own. Going back to an older version is the
/// person's decision (`dnf downgrade`), it is never done silently. A running `dnf` cannot be cancelled. The rules around it
/// (the file is what the command named, the way back, a commit) are `fs_kernel_os::Native`'s; the one elevated command of a
/// write step runs through the `RootRun` the rules hand in, so this object never holds a right of its own.
///
/// The caller holds the package lock: two writes for one package at the same time are not guarded here.
pub struct Rpm {
    name: PackageSystemName,
    dir: PathBuf,
    /// Proves the program that is elevated (`dnf`) as a system tool before every root run.
    pub(crate) places: Arc<dyn Places>,
    pub(crate) dnf: PathBuf,
    /// `Some`: every install run is sealed - no weak dependencies, and these repositories are off for it. Each id is a word compiled
    /// into the caller (`&'static str`, checked as a `RepoId` when it is handed in): an elevated run takes no run-time text.
    pub(crate) sealed: Option<Vec<&'static str>>,
    /// `Some`: a sealed run starts only when the rpm db already trusts this key (it is never imported by a run).
    pub(crate) trusted: Option<Fingerprint>,
    /// Where the processes are listed (`/proc`); a test gives its own folder.
    proc: PathBuf,
    /// Where the system lists the locks it holds (`/proc/locks`) and the lock files of `rpm`; a test gives its own.
    pub(crate) locks: PathBuf,
    pub(crate) lock_files: Vec<PathBuf>,
    pub(crate) commander: Box<dyn Commander>,
    /// The digest of every file this object wrote for `dnf`, by path: read again before the file is asked and before it is installed.
    pub(crate) prepared: crate::packages::rpm::prepared::Prepared,
    /// A tool made up for the tests (the kernel proves a real file; a test has none): never set in a release.
    #[cfg(test)]
    pub(crate) made_up_tool: Option<TrustedProgram>,
}

/// The ids of `off`, each checked as a plain repository id: none can be read as an option of `dnf`.
fn checked_ids(off: &[&'static str]) -> Result<Vec<&'static str>, OsRefusal> {
    off.iter()
        .map(|id| {
            RepoId::parse(id)
                .map(|_| *id)
                .ok_or_else(|| OsRefusal::forbidden("repository-id-not-plain"))
        })
        .collect()
}

impl std::fmt::Debug for Rpm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rpm")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Rpm {
    /// The object of this system whose install runs are sealed (there is no unsealed constructor outside the tests): `dir` is a
    /// private folder for the file handed to `dnf`; `places` proves `dnf` before it is elevated; `dnf` takes no weak dependencies, and the
    /// repositories of `off` (those of them this system has) are switched off for that one run. What the files need
    /// must then be among the files, installed already, or in another repository; else `dnf` fails and nothing
    /// changes. The ids are words compiled into the caller: an elevated run takes no run-time text.
    ///
    /// # Errors
    /// `Forbidden`: an id of `off` is not a plain repository id (`RepoId::parse`), so it could be read as an option.
    pub fn sealed(
        dir: &Path,
        places: Arc<dyn Places>,
        off: &[&'static str],
    ) -> Result<Self, OsRefusal> {
        let off = checked_ids(off)?;
        Ok(Self::with_commander(dir, places, Box::new(SystemCommander)).sealing(off))
    }

    /// [`Rpm::sealed`] that also starts a run only while the rpm db already trusts `key` (`key-missing` otherwise). No run ever
    /// imports a key: with an empty `gpgkey` list for every repository `-y` only confirms the transaction.
    ///
    /// # Errors
    /// As [`Rpm::sealed`].
    pub fn sealed_trusting(
        dir: &Path,
        places: Arc<dyn Places>,
        off: &[&'static str],
        key: Fingerprint,
    ) -> Result<Self, OsRefusal> {
        Ok(Self::sealed(dir, places, off)?.trusting(key))
    }

    pub(crate) fn with_commander(
        dir: &Path,
        places: Arc<dyn Places>,
        commander: Box<dyn Commander>,
    ) -> Self {
        Self {
            name: PackageSystemName::parse("rpm").expect("rpm is a plain name"),
            dir: dir.to_owned(),
            places,
            dnf: PathBuf::from(DNF),
            sealed: None,
            trusted: None,
            proc: PathBuf::from("/proc"),
            locks: PathBuf::from("/proc/locks"),
            lock_files: LOCKS.iter().map(PathBuf::from).collect(),
            commander,
            prepared: crate::packages::rpm::prepared::Prepared::default(),
            #[cfg(test)]
            made_up_tool: None,
        }
    }

    pub(crate) fn sealing(mut self, repos: Vec<&'static str>) -> Self {
        self.sealed = Some(repos);
        self
    }

    pub(crate) fn trusting(mut self, key: Fingerprint) -> Self {
        self.trusted = Some(key);
        self
    }

    #[cfg(test)]
    pub(crate) fn looking_at(mut self, proc: &Path) -> Self {
        proc.clone_into(&mut self.proc);
        self
    }

    /// The tool `dnf` is elevated from, proved by the places like the real one (a test names a path the proof refuses).
    #[cfg(test)]
    pub(crate) fn at_tool(mut self, dnf: PathBuf) -> Self {
        self.dnf = dnf;
        self.made_up_tool = None;
        self
    }

    /// The private folder, as a test builds it.
    #[cfg(test)]
    pub(crate) fn in_folder(mut self, dir: &Path) -> Self {
        dir.clone_into(&mut self.dir);
        self
    }

    /// The list of locks of the system and the lock files of `rpm`, as a test builds them.
    #[cfg(test)]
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
        use fs_kernel_os::{PackageSystem, Presence};
        match self.state(name) {
            Ok(Presence::Present(version)) => Version::parse(version.as_str()),
            _ => None,
        }
    }

    /// Whether a program of the installed package runs: its files (`rpm -ql`) against the processes. `Unknown` counts as yes.
    ///
    /// # Errors
    /// `rpm` cannot list the files of the package.
    pub fn running(&self, name: &PackageName) -> Result<Running, OsRefusal> {
        Ok(processes::running(&self.files_of(name)?, &self.proc))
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
