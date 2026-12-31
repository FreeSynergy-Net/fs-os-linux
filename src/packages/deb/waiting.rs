//! A `deb` file that waits in the private folder.
//!
//! Pattern: RAII guard - dropping a [`Waiting`] removes the file (`PrivateFile`). It reads what the file holds with `dpkg-deb`; its
//! install step is refused in the first tag (a deb step is not in the plan grammar).

use fs_core_os::{Order, OsRefusal as Refusal, PlanStep, Prepared};
use fs_core_value::{CheckedName as _, PackageName, Version};
use fs_lib_system_program::{Ended, PrivateFile};

use crate::packages::deb::object::{Deb, READ, failed};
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
        let name = PackageName::parse(name).map_err(|_| failed("unreadable-package"))?;
        Ok((name, Version::parse(read::upstream(version)).ok()))
    }

    /// A deb step is not in the plan grammar of the first tag: refused, never built.
    fn install(&self, _order: &Order<'_>) -> Result<PlanStep, Refusal> {
        Err(crate::packages::deb::object::not_in_the_plan())
    }
}
