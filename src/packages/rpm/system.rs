//! Pattern: Strategy - the format `rpm` as a `fs_os_contract::PackageSystem`: what is installed, where a package came from, the file
//! that waits for `dnf`, the removal, whether `rpm` is at work. The batch question answers with a constant number of `rpm` calls.

use std::ffi::OsStr;
use std::path::Path;

use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_lib_system_program::PrivateFile;
use fs_os_contract::{
    Fact, InstalledList, Launch, Origin, OsRefusal, PackageSystem, PackageSystemName, PackageWork,
    Prepared, Presence, Reach, RootRun, Together,
};

use crate::packages::rpm::answers::states;
use crate::packages::rpm::dnf::succeeded;
use crate::packages::rpm::launchable;
use crate::packages::rpm::object::{NAME_AND_VERSION, Rpm};

impl Rpm {
    /// What `rpm` says of each of `names` in ONE call, in order.
    fn presences(&self, names: &[PackageName]) -> Vec<Result<Presence, OsRefusal>> {
        if names.is_empty() {
            return Vec::new();
        }
        let mut args = vec!["-q", "--qf", NAME_AND_VERSION, "--"];
        args.extend(names.iter().map(PackageName::as_str));
        match self.ask(&args) {
            Ok(ended) => states(&ended, names),
            Err(refused) => names.iter().map(|_| Err(refused.clone())).collect(),
        }
    }
}

impl Together for Rpm {
    fn install(&self, files: &[&OsStr], root: RootRun<'_>) -> Result<(), OsRefusal> {
        let files: Vec<&Path> = files.iter().map(Path::new).collect();
        self.install_files(&files, root)
    }
}

impl PackageSystem for Rpm {
    fn name(&self) -> &PackageSystemName {
        self.name_of_system()
    }

    /// Only an answer for exactly this name counts (`rpm -q` also takes `name-version`).
    fn state(&self, name: &PackageName) -> Result<Presence, OsRefusal> {
        self.presences(std::slice::from_ref(name)).remove(0)
    }

    fn prepare<'a>(
        &'a self,
        _: &PackageName,
        bytes: &[u8],
    ) -> Result<Box<dyn Prepared + 'a>, OsRefusal> {
        let file = PrivateFile::write(self.dir(), "rpm", bytes)
            .map_err(|e| OsRefusal::failed(&e.to_string()))?;
        self.prepared.remember(file.path(), bytes);
        Ok(Box::new(Waiting { of: self, file }))
    }

    fn together(&self) -> Option<&dyn Together> {
        Some(self)
    }

    fn at_work(&self) -> PackageWork {
        self.work()
    }

    fn origin(&self, name: &PackageName) -> Result<Origin, OsRefusal> {
        self.origins(&[name]).remove(0)
    }

    fn launchable(&self, name: &PackageName) -> Result<Option<Launch>, OsRefusal> {
        let bin = [Path::new("/usr/bin")];
        Ok(launchable::find(name, &self.files_of(name)?, &bin, 0))
    }

    /// ONE `rpm` call for all states, ONE for the signatures of the packages that are installed (and a second one only for those
    /// whose claims the rpm 6 tag did not give): never one process per name.
    fn facts(&self, names: &[PackageName]) -> Vec<(PackageName, Fact)> {
        let states = self.presences(names);
        let asked: Vec<&PackageName> = names
            .iter()
            .zip(&states)
            .filter(|(_, state)| matches!(state, Ok(Presence::Present(_) | Presence::Unknown)))
            .map(|(name, _)| name)
            .collect();
        let mut origins = self.origins(&asked).into_iter();
        names
            .iter()
            .zip(states)
            .map(|(name, state)| {
                let fact = match state {
                    Ok(Presence::Absent) => Ok((Presence::Absent, Origin::Unknown)),
                    Ok(present) => match origins.next() {
                        Some(Ok(origin)) => Ok((present, origin)),
                        Some(Err(refused)) => Err(refused),
                        None => Err(OsRefusal::failed("rpm: no answer")),
                    },
                    Err(refused) => Err(refused),
                };
                (name.clone(), fact)
            })
            .collect()
    }

    /// `rpm` lists everything of the system, as the person, without a password.
    fn reach(&self) -> Reach {
        Reach::All
    }

    fn list_installed(&self) -> Result<InstalledList, OsRefusal> {
        self.installed_list()
    }

    fn remove(&self, name: &PackageName, root: RootRun<'_>) -> Result<(), OsRefusal> {
        self.remove_package(name, root)
    }
}

/// An `rpm` file that waits in the private folder; dropping it removes the file.
struct Waiting<'a> {
    of: &'a Rpm,
    file: PrivateFile,
}

impl Waiting<'_> {
    fn path(&self) -> Result<&str, OsRefusal> {
        self.file
            .path()
            .to_str()
            .ok_or_else(|| OsRefusal::failed("path-not-utf8"))
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.of.prepared.forget(self.file.path());
    }
}

impl Prepared for Waiting<'_> {
    /// `--nomanifest`: a file that is no package is never read as a list of other packages.
    fn holds(&self) -> Result<(PackageName, Option<Version>), OsRefusal> {
        self.of.prepared.unchanged(self.file.path())?;
        let args = [
            "-qp",
            "--nomanifest",
            "--qf",
            NAME_AND_VERSION,
            "--",
            self.path()?,
        ];
        let ended = self.of.ask(&args)?;
        succeeded("rpm", &ended)?;
        let mut lines = ended.out.lines();
        match (lines.next().and_then(|l| l.split_once('|')), lines.next()) {
            (Some((name, version)), None) => {
                let name = PackageName::parse(name)
                    .map_err(|_| OsRefusal::failed("unreadable-package"))?;
                Ok((name, Version::parse(version).ok()))
            }
            _ => Err(OsRefusal::failed("unreadable-package")),
        }
    }

    /// A local rpm needs no fresh repository metadata (measured 2026-11-08: a refresh of all repositories is what makes
    /// `dnf install` slow); dnf still downloads metadata when there is none.
    fn install(&self, root: RootRun<'_>) -> Result<(), OsRefusal> {
        self.of.install_files(&[self.file.path()], root)
    }

    fn operand(&self) -> Option<&OsStr> {
        Some(self.file.path().as_os_str())
    }
}
