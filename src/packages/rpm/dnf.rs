//! Pattern: Strategy - the runs of `dnf` and `rpmkeys`: the person's questions (the pinned key, the repositories) and the one
//! elevated command of a write step.
//!
//! The elevated run goes through the `RootRun` the rules around a package system hand in (`fs_module_packages_system::Native`): `dnf` is proved
//! a tool of the system first (`fs_module_packages_system::trust_system_tool`: on the closed list of this family, owned by root at every level,
//! no link), the host's `Privilege` asks the person EVERY time. This file never starts `pkexec` itself. Every argument of the
//! elevated run is typed (`Argument`): the words of this file, the package name, the files of the private folder; the names and
//! files come after `--`.

use std::path::Path;

use fs_lib_system_program::Ended;
use fs_module_packages_system::{
    Anchor, Argument, ElevatedRun, Ended as Elevated, OsRefusal, PackageName, PrivatePath, RootRun,
    TrustedProgram, trust_system_tool,
};

use crate::packages::rpm::object::{DNF, RPMKEYS, Rpm};

/// The place of the tools of this kind: a constant, never a setting.
const TOOLS: &str = "/usr/bin";

/// The closed list of elevatable tools: exactly the real file of `dnf` (`/usr/bin/dnf` is a link, which the proof refuses), a constant of this kind.
fn elevatable() -> Vec<std::path::PathBuf> {
    vec![std::path::PathBuf::from(DNF)]
}

/// What makes `-y` unable to import a key (measured 2026-12-21, dnf5 5.4.10, root, packages signed by a key unknown to the rpm
/// db): with the default `-y` imports the key a repository names in `gpgkey` and installs; with an empty `gpgkey` list for every
/// repository the run fails with "Signature verification failed" and the key list stays as it was. `-y` then only confirms the
/// transaction. Every package, a local file and every dependency, must verify against a key the rpm db already trusts.
pub(crate) const KEY_GUARDS: [&str; 3] = [
    "--setopt=*.gpgkey=",
    "--setopt=*.gpgcheck=1",
    "--setopt=localpkg_gpgcheck=1",
];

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

impl Rpm {
    /// `key-missing`: the key of the pin is not in the rpm db. Asked as the person (`rpmkeys --list`, no root); a run
    /// never imports a key, the person does it in one visible step. A db that cannot be asked also refuses.
    fn key_present(&self) -> Result<(), OsRefusal> {
        let Some(key) = &self.trusted else {
            return Ok(());
        };
        let ended = self
            .commander
            .run(RPMKEYS, &["--list"])
            .map_err(|e| OsRefusal::failed(&e.0))?;
        let listed = ended.code == Some(0)
            && ended
                .out
                .lines()
                .any(|l| l.split_whitespace().next() == Some(key.as_str()));
        if listed {
            Ok(())
        } else {
            Err(OsRefusal::failed("key-missing"))
        }
    }

    /// The options of a sealed run. `dnf` refuses to switch off a repository it does not know, so it is asked (as the
    /// person) which ones it has; when it cannot be asked, nothing is installed.
    fn seal(&self) -> Result<Vec<Argument>, OsRefusal> {
        let Some(repos) = &self.sealed else {
            return Ok(Vec::new());
        };
        let mut options = vec![Argument::Flag("--setopt=install_weak_deps=False")];
        if repos.is_empty() {
            return Ok(options);
        }
        let program = self
            .dnf
            .to_str()
            .ok_or_else(|| OsRefusal::failed("path-not-utf8"))?;
        let ended = self
            .commander
            .run(program, &["repolist", "--all"])
            .map_err(|e| OsRefusal::failed(&e.0))?;
        if ended.code != Some(0) {
            return Err(OsRefusal::failed(&format!(
                "repositories-unknown: {}",
                ended.error_text()
            )));
        }
        let known = |id: &str| {
            let mut lines = ended.out.lines();
            lines.any(|l| l.split_whitespace().next() == Some(id))
        };
        // the option and its value as two words (`--disablerepo <id>`, measured with dnf5 5.4: the same as `--disablerepo=<id>`):
        // the id is a word compiled into the caller, never text joined at run time
        for id in repos.iter().copied().filter(|id| known(id)) {
            options.push(Argument::Flag("--disablerepo"));
            options.push(Argument::Flag(id));
        }
        Ok(options)
    }

    /// The proof of `dnf`: the kernel walks the real file (on the closed list of this family, below a tools place, no link, owned
    /// by root at every level).
    fn dnf_tool(&self) -> Result<TrustedProgram, OsRefusal> {
        let tools = Anchor::new(TOOLS)
            .map(|anchor| vec![anchor])
            .map_err(|e| OsRefusal::cannot_prove(&e.to_string()))?;
        trust_system_tool(&tools, &elevatable(), &self.dnf)
            .map_err(|refused| OsRefusal::forbidden(&refused.to_string()))
    }

    /// The elevated run of `dnf` with `arguments`; only a proved tool with the identity of its checked file is ever elevated.
    pub(crate) fn elevated(&self, arguments: Vec<Argument>) -> Result<ElevatedRun, OsRefusal> {
        #[cfg(test)]
        if let Some(tool) = &self.made_up_tool {
            return ElevatedRun::made_up_for_kit(tool.clone(), arguments);
        }
        ElevatedRun::new(self.dnf_tool()?, arguments)
    }

    /// The ONE elevated command: `dnf` with `arguments`, proved a system tool first, run through `root`.
    fn dnf_as_root(&self, arguments: Vec<Argument>, root: RootRun<'_>) -> Result<(), OsRefusal> {
        let run = self.elevated(arguments)?;
        match root.run(&run)?.ended() {
            Elevated::Succeeded => Ok(()),
            Elevated::TimedOut => Err(OsRefusal::failed("dnf timed out")),
            _ => Err(OsRefusal::failed("dnf failed")),
        }
    }

    /// ONE run of `dnf` for all `files`: one transaction of the system, one confirmation. Each file must be a regular file of the
    /// private folder of this object (no link, no `.` or `..` part), else nothing runs.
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
        self.key_present()?;
        let seal = self.seal()?;
        let mut arguments: Vec<Argument> = ["install", "-y", "--setopt=metadata_expire=never"]
            .into_iter()
            .chain(KEY_GUARDS)
            .map(Argument::Flag)
            .collect();
        arguments.extend(seal);
        arguments.push(Argument::EndOfOptions);
        arguments.extend(files);
        self.dnf_as_root(arguments, root)
    }

    /// `dnf remove` of the package, as the one elevated command.
    pub(crate) fn remove_package(
        &self,
        name: &PackageName,
        root: RootRun<'_>,
    ) -> Result<(), OsRefusal> {
        let arguments = vec![
            Argument::Flag("remove"),
            Argument::Flag("-y"),
            Argument::EndOfOptions,
            Argument::Package(name.clone()),
        ];
        self.dnf_as_root(arguments, root)
    }
}
