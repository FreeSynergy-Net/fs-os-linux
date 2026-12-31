//! The system `deb`: the lines for `dpkg` and `apt-get`.
//!
//! Pattern: Strategy - [`Deb`] is a kind of `PackageSystem`; the rules around it (the file is what was asked, the way back) are
//! `Native`'s of the contract crate.
//!
//! Write steps: none in the first tag. A `deb` install or remove is refused (`PlanSystem` has no `deb`: the helper verifies no signature of
//! a deb at root); the reads (state, origin, list) are as before. Nothing here can run as root.

use std::path::{Path, PathBuf};

use fs_core_os::{
    OsRefusal as Refusal, PackageSystem, PackageSystemName, PlanStep, Prepared, Presence,
};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_lib_system_program::{Commander, Ended, PrivateFile, SystemCommander};

use crate::packages::deb::waiting::Waiting;

pub(crate) fn failed(detail: &str) -> Refusal {
    Refusal::failed(detail)
}

const DPKG: &str = "/usr/bin/dpkg";
pub(crate) const QUERY: &str = "/usr/bin/dpkg-query";
pub(crate) const READ: &str = "/usr/bin/dpkg-deb";

/// The `deb` system: how `dpkg` and `apt-get` are spoken to.
///
/// There is no tree of our own. The caller holds the package lock: two writes for one package at the same time are not guarded here.
pub struct Deb {
    dir: PathBuf,
    pub(crate) commander: Box<dyn Commander>,
}

impl std::fmt::Debug for Deb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deb")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Deb {
    /// The system. `dir` is a private folder for the file `dpkg-deb` reads.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self::with_commander(dir, Box::new(SystemCommander))
    }

    pub(crate) fn with_commander(dir: &Path, commander: Box<dyn Commander>) -> Self {
        Self {
            dir: std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned()),
            commander,
        }
    }

    pub(crate) fn ask(&self, program: &str, args: &[&str]) -> Result<Ended, Refusal> {
        self.commander.run(program, args).map_err(|e| failed(&e.0))
    }

    /// The version of the installed deb called `name` (upstream part, without the `-1` revision; `0.1.0~rc.6` is read as
    /// `0.1.0-rc.6`), if there is one.
    #[must_use]
    pub fn installed_version(&self, name: &PackageName) -> Option<Version> {
        match self.state(name) {
            Ok(Presence::Present(version)) => Version::parse(version.as_str()).ok(),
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
                        Some('i') => Some(Version::parse(version.trim()).ok()),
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

    fn reach(&self) -> fs_core_os::Reach {
        Self::list_reach()
    }

    fn list_installed(&self) -> Result<fs_core_os::InstalledList, Refusal> {
        self.installed_list()
    }

    /// A deb step is not in the plan grammar of the first tag (`PlanSystem` knows `rpm` only): it is refused, never built.
    fn remove(&self, _name: &PackageName) -> Result<PlanStep, Refusal> {
        Err(not_in_the_plan())
    }
}

/// The refusal of every write step of `deb`: the helper verifies no signature of a deb at root, so a deb step comes later with its own rows.
pub(crate) fn not_in_the_plan() -> Refusal {
    Refusal::unsupported(
        "package.write",
        "deb is not in the install plan of the first tag",
    )
}
