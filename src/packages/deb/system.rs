//! Pattern: Strategy - the format `deb` as a `fs_kernel_os::PackageSystem`: what is installed, the file that waits for `apt-get`, the
//! removal. The system (`dpkg`) owns the files of a deb, so the facts come from `dpkg-query`, never from a list of our own.

use std::ffi::OsStr;
use std::path::Path;

use fs_kernel_os::{
    OsRefusal, PackageName, PackageSystem, PackageSystemName, Prepared, Presence, RootRun,
    Together, Version,
};
use fs_lib_system_program::PrivateFile;

use crate::packages::deb::apt::succeeded;
use crate::packages::deb::control::{fields, upstream};
use crate::packages::deb::object::{Deb, QUERY, READ};

impl Together for Deb {
    fn install(&self, files: &[&OsStr], root: RootRun<'_>) -> Result<(), OsRefusal> {
        let files: Vec<&Path> = files.iter().map(Path::new).collect();
        self.install_files(&files, root)
    }
}

impl PackageSystem for Deb {
    fn name(&self) -> &PackageSystemName {
        self.name_of_system()
    }

    /// The status says it: `ii` is installed, `rc` is removed with its configuration left behind (not installed), anything between
    /// (half installed, not configured) is there with a version that does not count.
    fn state(&self, name: &PackageName) -> Result<Presence, OsRefusal> {
        let args = [
            "-W",
            "-f=${db:Status-Abbrev}|${source:Upstream-Version}\n",
            "--",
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
                        Some('i') => Some(Version::parse(version.trim())),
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
            _ => Err(OsRefusal::failed(&format!(
                "dpkg-query: {}",
                ended.error_text()
            ))),
        }
    }

    fn prepare<'a>(
        &'a self,
        _: &PackageName,
        bytes: &[u8],
    ) -> Result<Box<dyn Prepared + 'a>, OsRefusal> {
        let file = PrivateFile::write(self.dir(), "deb", bytes)
            .map_err(|e| OsRefusal::failed(&e.to_string()))?;
        self.prepared.remember(file.path(), bytes);
        Ok(Box::new(Waiting { of: self, file }))
    }

    /// Only a name that is installed exactly so comes to a removal (`apt-get` would read an unknown name with a `.` as a pattern and
    /// remove everything that matches).
    fn together(&self) -> Option<&dyn Together> {
        Some(self)
    }

    fn remove(&self, name: &PackageName, root: RootRun<'_>) -> Result<(), OsRefusal> {
        self.remove_package(name, root)
    }
}

/// A `deb` file that waits in the private folder; dropping it removes the file.
struct Waiting<'a> {
    of: &'a Deb,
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
    /// The interim reader: `dpkg-deb -f` as the person on the private copy of the checked bytes (measured again first).
    fn holds(&self) -> Result<(PackageName, Option<Version>), OsRefusal> {
        self.of.prepared.unchanged(self.file.path())?;
        let ended = self
            .of
            .ask(READ, &["-f", "--", self.path()?, "Package", "Version"])?;
        succeeded("dpkg-deb", &ended)?;
        let (name, version) =
            fields(&ended.out).ok_or_else(|| OsRefusal::failed("unreadable-package"))?;
        let name = PackageName::new(name).ok_or_else(|| OsRefusal::failed("unreadable-package"))?;
        Ok((name, Version::parse(upstream(version))))
    }

    fn install(&self, root: RootRun<'_>) -> Result<(), OsRefusal> {
        self.of.install_files(&[self.file.path()], root)
    }

    fn operand(&self) -> Option<&OsStr> {
        Some(self.file.path().as_os_str())
    }
}
