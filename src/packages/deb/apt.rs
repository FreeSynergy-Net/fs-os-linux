//! Pattern: Strategy - the elevated runs of `apt-get`: the one elevated command of a write step.
//!
//! The run goes through the `RootRun` the rules around a package system hand in (`fs_kernel_os::Native`): `apt-get` is proved a tool
//! of the system first (`fs_kernel_os::trust_system_tool`: on the closed list of this family, owned by root at every level, no link),
//! the host's `Privilege` asks the person EVERY time. This file never starts `pkexec` itself. Every argument of the run is typed
//! (`Argument`): the words of this file, the package name, the files of the private folder; names and files come after `--`.
//!
//! The kernel has no dedicated end-of-options `Argument` variant yet (open request of card P6), so `--` is the compiled-in word
//! `Argument::Flag("--")`, exactly as the kind `rpm` does it.

use std::path::Path;

use fs_kernel_os::{
    Anchor, Argument, ElevatedRun, Ended as Elevated, OsRefusal, PackageName, PrivatePath, RootRun,
    TrustedProgram, trust_system_tool,
};
use fs_lib_system_program::Ended;

use crate::packages::deb::object::{APT, Deb};

/// `Ok` when the program ended with code 0, else a refusal that names the program, the code and the text it wrote.
pub(crate) fn succeeded(program: &str, ended: &Ended) -> Result<(), OsRefusal> {
    if ended.code == Some(0) {
        return Ok(());
    }
    let code = ended
        .code
        .map_or_else(|| "signal".to_owned(), |c| c.to_string());
    Err(OsRefusal::failed(&format!(
        "{program} {code}: {}",
        ended.error_text()
    )))
}

impl Deb {
    /// The proof of `apt-get`: the kernel walks the real file (on the closed list of this family, below a tools place, no link, owned
    /// by root at every level).
    fn apt_tool(&self) -> Result<TrustedProgram, OsRefusal> {
        trust_system_tool(self.places.as_ref(), Path::new(APT))
            .map_err(|refused| OsRefusal::forbidden(&refused.to_string()))
    }

    /// The elevated run of `apt-get` with `arguments`; only a proved tool with the identity of its checked file is ever elevated.
    pub(crate) fn elevated(&self, arguments: Vec<Argument>) -> Result<ElevatedRun, OsRefusal> {
        #[cfg(test)]
        if let Some(tool) = &self.made_up_tool {
            return ElevatedRun::made_up_for_kit(tool.clone(), arguments);
        }
        ElevatedRun::new(self.apt_tool()?, arguments)
    }

    /// The ONE elevated command: `apt-get` with `arguments`, proved a system tool first, run through `root`.
    fn apt_as_root(&self, arguments: Vec<Argument>, root: RootRun<'_>) -> Result<(), OsRefusal> {
        let run = self.elevated(arguments)?;
        match root.run(&run)?.ended() {
            Elevated::Succeeded => Ok(()),
            Elevated::TimedOut => Err(OsRefusal::failed("apt-get timed out")),
            _ => Err(OsRefusal::failed("apt-get failed")),
        }
    }

    /// ONE run of `apt-get` for all `files`: one transaction of the system, one confirmation. Each file must be a regular file of the
    /// private folder of this object, unchanged since it was written (no link, no `.` or `..` part), else nothing runs.
    ///
    /// `apt-get` treats an argument that contains a `/` as a file; the private files have absolute paths. `--no-remove`: unlike
    /// `dnf`, `apt-get` would otherwise take conflicting packages away without asking.
    pub(crate) fn install_files(
        &self,
        files: &[&Path],
        root: RootRun<'_>,
    ) -> Result<(), OsRefusal> {
        let place = Anchor::new(self.dir())
            .map_err(|_| OsRefusal::forbidden("private-folder-not-absolute"))?;
        let files = files
            .iter()
            .map(|file| {
                self.prepared.unchanged(file)?;
                PrivatePath::new(&place, file).map(Argument::File)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut arguments: Vec<Argument> = ["install", "-y", "--no-remove", "--"]
            .into_iter()
            .map(Argument::Flag)
            .collect();
        arguments.extend(files);
        self.apt_as_root(arguments, root)
    }

    /// `apt-get remove` of the package, as the one elevated command.
    pub(crate) fn remove_package(
        &self,
        name: &PackageName,
        root: RootRun<'_>,
    ) -> Result<(), OsRefusal> {
        let arguments = vec![
            Argument::Flag("remove"),
            Argument::Flag("-y"),
            Argument::Flag("--"),
            Argument::Package(name.clone()),
        ];
        self.apt_as_root(arguments, root)
    }
}
