//! The system `deb`: the lines for `dpkg` and `apt-get`.
//!
//! Pattern: Strategy - [`Deb`] is a kind of `PackageSystem`; the rules around it (the file is what was asked, it must have arrived,
//! put back what was switched) are `Native`'s of the system crate.
//!
//! Elevation: the ONE elevated command of a write step is `apt-get`, built from the tool the system crate proves (`tool::prove`) and typed
//! arguments (reviewed flags, `--`, files of the private place or a package name), run through the `RootRun` the step received: the
//! person is asked every time, and nothing else here can run as root. Written with AI help (Claude Sonnet 5.5).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[cfg(all(test, fs_core_os_fake))]
use fs_core_os::{Anchor, PrivatePath};
use fs_core_os::{
    Argument, OsRefusal as Refusal, PackageSystem, PackageSystemName, Prepared, Presence, RootRun,
    Together, TrustedTool,
};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_lib_system_program::{Commander, Ended, PrivateFile, SystemCommander};

use crate::packages::deb::waiting::Waiting;
use crate::packages::deb::{flags, tool};

/// The detail of the refusal of every elevated install of a local file.
pub(crate) const LOCAL_FILE_REFUSED: &str = "local-file-needs-root-owned-copy";

pub(crate) fn failed(detail: &str) -> Refusal {
    Refusal::failed(detail)
}

const DPKG: &str = "/usr/bin/dpkg";
const QUERY: &str = "/usr/bin/dpkg-query";
pub(crate) const READ: &str = "/usr/bin/dpkg-deb";

/// The `deb` system: how `dpkg` and `apt-get` are spoken to.
///
/// `apt-get` works on the system; there is no tree of our own. Going back to an older version is the person's decision and is
/// never done silently. A running `apt-get` cannot be cancelled. The caller holds the package lock: two writes for one package at
/// the same time are not guarded here.
pub struct Deb {
    dir: PathBuf,
    pub(crate) commander: Box<dyn Commander>,
    /// A tool made up for the tests (the system crate proves a real file; a test has none): never set in a release.
    #[cfg(all(test, fs_core_os_fake))]
    pub(crate) made_up_tool: Option<(std::path::PathBuf, fn(&std::path::Path) -> TrustedTool)>,
}

impl std::fmt::Debug for Deb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deb")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Deb {
    /// The system. `dir` is a private folder for the file handed to `apt-get`; the tool that is elevated is proved on every run.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self::with_commander(dir, Box::new(SystemCommander))
    }

    pub(crate) fn with_commander(dir: &Path, commander: Box<dyn Commander>) -> Self {
        Self {
            dir: std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned()),
            commander,
            #[cfg(all(test, fs_core_os_fake))]
            made_up_tool: None,
        }
    }

    // `self` carries the made-up tool of a test only
    #[cfg_attr(not(all(test, fs_core_os_fake)), allow(clippy::unused_self))]
    fn apt_tool(&self) -> Result<TrustedTool, Refusal> {
        #[cfg(all(test, fs_core_os_fake))]
        if let Some((path, make)) = &self.made_up_tool {
            return Ok(make(path));
        }
        tool::prove()
    }

    pub(crate) fn ask(&self, program: &str, args: &[&str]) -> Result<Ended, Refusal> {
        self.commander.run(program, args).map_err(|e| failed(&e.0))
    }

    /// The arguments of ONE install of `files` (rows only until the root-owned copy exists, see [`Deb::install_files`]): the reviewed flags, `--`, then each file, which must be a regular file of the private place.
    #[cfg(all(test, fs_core_os_fake))]
    pub(crate) fn install_arguments(&self, files: &[&Path]) -> Result<Vec<Argument>, Refusal> {
        let place = Anchor::new(&self.dir).map_err(|e| Refusal::forbidden(&e.to_string()))?;
        let mut arguments = flags::before_positionals(&flags::INSTALL);
        for file in files {
            arguments.push(Argument::File(PrivatePath::new(&place, file)?));
        }
        Ok(arguments)
    }

    /// ONE run of `apt-get` for all `files`: one transaction of the system, one confirmation.
    ///
    /// Refused in code, always: `apt-get` and `dpkg` check no signature of a local file, and the file lies in the person's private
    /// place, so a process of the same user could swap it between our check and the root read. Until root installs a ROOT-OWNED copy
    /// of exactly the `Staged` bytes with the digest checked again as root (card in the CHECKLIST), no local file is installed
    /// elevated by this kind.
    pub(crate) fn install_files(_files: &[&Path], _root: RootRun<'_>) -> Result<(), Refusal> {
        Err(Refusal::forbidden(LOCAL_FILE_REFUSED))
    }

    /// The arguments of the removal of `name`: the reviewed flags, `--`, the name (a plain name, never a file).
    pub(crate) fn remove_arguments(name: &PackageName) -> Vec<Argument> {
        let mut arguments = flags::before_positionals(&flags::REMOVE);
        arguments.push(Argument::Package(name.clone()));
        arguments
    }

    /// The version of the installed deb called `name` (upstream part, without the `-1` revision; `0.1.0~rc.6` is read as
    /// `0.1.0-rc.6`), if there is one.
    #[must_use]
    pub fn installed_version(&self, name: &PackageName) -> Option<Version> {
        match self.state(name) {
            Ok(Presence::Present(version)) => crate::packages::version_of(version.as_str()),
            Ok(Presence::Absent | Presence::Unknown) | Err(_) => None,
        }
    }

    /// Which installed deb the file belongs to (the line of `dpkg -S`); `None` when none does or `dpkg` cannot say. A cross-check,
    /// never to be believed over a list of our own.
    #[must_use]
    pub fn owner_of(&self, path: &Path) -> Option<String> {
        let path = std::path::absolute(path).ok()?;
        let ended = self.ask(DPKG, &["-S", path.to_str()?]).ok()?;
        let text = ended.out.trim();
        (ended.code == Some(0) && !text.is_empty()).then(|| text.to_owned())
    }
}

impl Together for Deb {
    fn install(&self, files: &[&OsStr], root: RootRun<'_>) -> Result<(), Refusal> {
        let files: Vec<&Path> = files.iter().copied().map(Path::new).collect();
        Self::install_files(&files, root)
    }
}

impl PackageSystem for Deb {
    fn name(&self) -> &PackageSystemName {
        static NAME: std::sync::OnceLock<PackageSystemName> = std::sync::OnceLock::new();
        NAME.get_or_init(|| {
            PackageSystemName::parse("deb")
                .unwrap_or_else(|_| unreachable!("`deb` is a plain name"))
        })
    }

    /// The status says it: `ii` is installed, `rc` is removed with its configuration left behind (not installed),
    /// anything between (half installed, not configured) is there with a version that does not count.
    fn state(&self, name: &PackageName) -> Result<Presence, Refusal> {
        let args = [
            "-W",
            "-f=${db:Status-Abbrev}|${source:Upstream-Version}\n",
            name.as_str(),
        ];
        let ended = self.ask(QUERY, &args)?;
        match ended.code {
            Some(0) => {
                let there: Vec<Option<Version>> = ended
                    .out
                    .lines()
                    .filter_map(|l| l.split_once('|'))
                    .filter_map(|(status, version)| match status.chars().nth(1) {
                        Some('n' | 'c') => None,
                        Some('i') => Some(crate::packages::version_of(version.trim())),
                        _ => Some(None),
                    })
                    .collect();
                Ok(match there.as_slice() {
                    [] => Presence::Absent,
                    [Some(one)] => Presence::present(&one.to_string()),
                    _ => Presence::Unknown,
                })
            }
            // dpkg-query answers 1 for "no packages found"
            Some(1) => Ok(Presence::Absent),
            _ => Err(failed(&format!("dpkg-query: {}", ended.error_text()))),
        }
    }

    fn prepare<'a>(
        &'a self,
        _name: &PackageName,
        bytes: &[u8],
    ) -> Result<Box<dyn Prepared + 'a>, Refusal> {
        let file =
            PrivateFile::write(&self.dir, "deb", bytes).map_err(|e| failed(&e.to_string()))?;
        Ok(Box::new(Waiting::new(self, file)))
    }

    /// Only a name that is installed exactly so comes here (`apt-get` would read an unknown name with a `.` as a pattern
    /// and remove everything that matches).
    fn together(&self) -> Option<&dyn Together> {
        Some(self)
    }

    fn remove(&self, name: &PackageName, root: RootRun<'_>) -> Result<(), Refusal> {
        tool::run(self.apt_tool()?, Self::remove_arguments(name), root)
    }
}
