//! A `deb` file that waits in the private folder.
//!
//! Pattern: RAII guard - dropping a [`Waiting`] removes the file (`PrivateFile`). It reads what the file holds with `dpkg-deb` and hands
//! it to `apt-get` as the one elevated command. Written with AI help (Claude Sonnet 5.5).

use std::ffi::OsStr;

use fs_core_os::{OsRefusal as Refusal, Prepared, RootRun};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_lib_system_program::{Ended, PrivateFile};

use crate::packages::deb::kind::{Deb, READ, failed};
use crate::packages::deb::read;

/// A `deb` file that waits in the private folder; dropping it removes the file.
pub(crate) struct Waiting<'a> {
    of: &'a Deb,
    file: PrivateFile,
}

/// A run of a program that ended with anything but 0 is a refusal naming the program and the code.
fn succeeded(program: &str, ended: &Ended) -> Result<(), Refusal> {
    if ended.code == Some(0) {
        return Ok(());
    }
    let code = ended
        .code
        .map_or_else(|| "signal".to_owned(), |c| c.to_string());
    Err(failed(&format!("{program} {code}: {}", ended.error_text())))
}

impl<'a> Waiting<'a> {
    pub(crate) fn new(of: &'a Deb, file: PrivateFile) -> Self {
        Self { of, file }
    }

    fn path(&self) -> Result<&str, Refusal> {
        self.file
            .path()
            .to_str()
            .ok_or_else(|| failed("path-not-utf8"))
    }
}

impl Prepared for Waiting<'_> {
    fn holds(&self) -> Result<(PackageName, Option<Version>), Refusal> {
        let ended = self
            .of
            .ask(READ, &["-f", self.path()?, "Package", "Version"])?;
        succeeded("dpkg-deb", &ended)?;
        let (name, version) =
            read::fields(&ended.out).ok_or_else(|| failed("unreadable-package"))?;
        let name = PackageName::parse(name)
            .ok()
            .ok_or_else(|| failed("unreadable-package"))?;
        Ok((name, crate::packages::version_of(read::upstream(version))))
    }

    /// `apt-get` treats an argument that contains a `/` as a file; the private file has an absolute path and stands after `--`.
    fn install(&self, root: RootRun<'_>) -> Result<(), Refusal> {
        Deb::install_files(&[self.file.path()], root)
    }

    fn operand(&self) -> Option<&OsStr> {
        Some(self.file.path().as_os_str())
    }
}
