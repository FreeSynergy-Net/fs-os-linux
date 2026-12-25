//! Pattern: Strategy - the `deb` package system ([`Deb`]): the lines for `dpkg`, `dpkg-query`, `dpkg-deb` and `apt-get`, kept in one
//! object that IS a `fs_kernel_os::PackageSystem` (the trait is in `system.rs`, the root runs of `apt-get` in `apt.rs`).
//!
//! Every package name and path handed to a tool comes after `--`, so no name or path is ever read as an option.

use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
use fs_kernel_os::TrustedProgram;
use fs_kernel_os::{
    OsRefusal, PackageName, PackageSystem, PackageSystemName, Places, Presence, Version,
};
use fs_kernel_types::contract_name::CheckedName;
use fs_lib_system_program::{Commander, Ended, SystemCommander};

pub(crate) const DPKG: &str = "/usr/bin/dpkg";
pub(crate) const QUERY: &str = "/usr/bin/dpkg-query";
pub(crate) const READ: &str = "/usr/bin/dpkg-deb";
/// The tool of this kind that is elevated, a constant on the closed list of this family (`crate::tools::elevatable`): `/usr/bin` is
/// named, never `/bin` (a link on a usr-merged system, which the proof refuses).
pub(crate) const APT: &str = "/usr/bin/apt-get";

/// The `deb` package system of this machine.
///
/// `apt-get` works on the system, and the system (`dpkg`) owns the files of a deb: there is no tree and no list of our own. Going
/// back to an older version is the person's decision and is never done silently. A running `apt-get` cannot be cancelled. The rules
/// around it (the file is what the command named, the way back, a commit) are `fs_kernel_os::Native`'s; the one elevated command of a
/// write step runs through the `RootRun` the rules hand in, so this object never holds a right of its own.
///
/// The caller holds the package lock: two writes for one package at the same time are not guarded here.
pub struct Deb {
    name: PackageSystemName,
    dir: PathBuf,
    /// Proves the program that is elevated (`apt-get`) as a system tool before every root run.
    pub(crate) places: Arc<dyn Places>,
    pub(crate) commander: Box<dyn Commander>,
    /// The bytes of every file this object wrote for `apt-get`, by path: compared again before the file is asked and before it is installed.
    pub(crate) prepared: crate::packages::deb::prepared::Prepared,
    /// A tool made up for the tests (the kernel proves a real file; a test has none): never set in a release.
    #[cfg(test)]
    pub(crate) made_up_tool: Option<TrustedProgram>,
}

impl std::fmt::Debug for Deb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deb")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Deb {
    /// The system. `dir` is a private folder for the file handed to `apt-get`; `places` proves the tool that is elevated.
    #[must_use]
    pub fn new(dir: &Path, places: Arc<dyn Places>) -> Self {
        Self::with_commander(dir, places, Box::new(SystemCommander))
    }

    pub(crate) fn with_commander(
        dir: &Path,
        places: Arc<dyn Places>,
        commander: Box<dyn Commander>,
    ) -> Self {
        Self {
            name: PackageSystemName::parse("deb").expect("deb is a plain name"),
            dir: dir.to_owned(),
            places,
            commander,
            prepared: crate::packages::deb::prepared::Prepared::default(),
            #[cfg(test)]
            made_up_tool: None,
        }
    }

    /// The private folder, as a test builds it.
    #[cfg(test)]
    pub(crate) fn in_folder(mut self, dir: &Path) -> Self {
        dir.clone_into(&mut self.dir);
        self
    }

    pub(crate) fn name_of_system(&self) -> &PackageSystemName {
        &self.name
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Asks `program` as the person (never elevated).
    pub(crate) fn ask(&self, program: &str, args: &[&str]) -> Result<Ended, OsRefusal> {
        self.commander
            .run(program, args)
            .map_err(|e| OsRefusal::failed(&e.0))
    }

    /// The version of the installed deb called `name` (upstream part, without the `-1` revision; `0.1.0~rc.6` is read as
    /// `0.1.0-rc.6`), if there is one.
    #[must_use]
    pub fn installed_version(&self, name: &PackageName) -> Option<Version> {
        match self.state(name) {
            Ok(Presence::Present(version)) => Version::parse(version.as_str()),
            Ok(Presence::Absent | Presence::Unknown) | Err(_) => None,
        }
    }

    /// Which installed deb the file belongs to (the line of `dpkg -S`); `None` when none does or `dpkg` cannot say. A cross-check,
    /// never to be believed over a list of our own.
    #[must_use]
    pub fn owner_of(&self, path: &Path) -> Option<String> {
        let path = std::path::absolute(path).ok()?;
        let ended = self.ask(DPKG, &["-S", "--", path.to_str()?]).ok()?;
        let text = ended.out.trim();
        (ended.code == Some(0) && !text.is_empty()).then(|| text.to_owned())
    }
}
