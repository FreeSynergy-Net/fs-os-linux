//! Pattern: Strategy - the question "what does this file need, and does the system have it" behind [`Requirements`],
//! and its object for `rpm` ([`Rpm`]).
//!
//! The question runs as the person, never as root. A file is asked only through its [`Staged`] bytes: those exist only
//! after the signature and the hash were checked (a hostile file never reaches the parser of `rpm` before that).
//! The answer is a courtesy so no root dialog is wasted; `dnf` stays the authority.

use fs_os_contract::OsRefusal;
use fs_os_contract::Staged;

use crate::packages::rpm::prepared::digest_of;
use fs_lib_system_program::PrivateFile;

use crate::packages::rpm::Rpm;
use crate::packages::rpm::capability::{Capability, Provision, Requirement};

/// Pattern: Strategy - what a package file needs of the system, and what the system has.
pub trait Requirements: Send + Sync {
    /// What the checked file requires. Blocking, no root rights.
    ///
    /// # Errors
    /// `failed` when the system cannot read the file or says something this object cannot read.
    fn of(&self, staged: &Staged) -> Result<Vec<Requirement>, OsRefusal>;

    /// Whether the system has something that provides `capability`. Blocking, no root rights.
    ///
    /// # Errors
    /// `failed` when the system cannot say; never read that as "missing".
    fn provided(&self, capability: &Capability) -> Result<Provision, OsRefusal>;

    /// What the checked file provides (`name`, or `name = version`). Blocking, no root rights. An object that cannot
    /// read it answers nothing, so no file of a set satisfies anything through it.
    ///
    /// # Errors
    /// `failed` when the system cannot read the file or says something this object cannot read.
    fn provides(&self, _staged: &Staged) -> Result<Vec<Requirement>, OsRefusal> {
        Ok(Vec::new())
    }

    /// Every provide of the installed packages that provide `capability`, with its version. Asked only after
    /// [`Requirements::provided`] answered `Provided`. An object that cannot tell answers nothing: then no version
    /// is known.
    ///
    /// # Errors
    /// `failed` when the system cannot say.
    fn versions(&self, _capability: &Capability) -> Result<Vec<Requirement>, OsRefusal> {
        Ok(Vec::new())
    }
}

impl Requirements for Rpm {
    fn of(&self, staged: &Staged) -> Result<Vec<Requirement>, OsRefusal> {
        self.requirements_of(staged)
    }

    fn provided(&self, capability: &Capability) -> Result<Provision, OsRefusal> {
        self.provision_of(capability)
    }

    fn provides(&self, staged: &Staged) -> Result<Vec<Requirement>, OsRefusal> {
        self.provides_of(staged)
    }

    fn versions(&self, capability: &Capability) -> Result<Vec<Requirement>, OsRefusal> {
        self.versions_of(capability)
    }
}

/// Every line as one dependency; one that cannot be read fails them all.
fn parsed(out: &str, unreadable: &str) -> Result<Vec<Requirement>, OsRefusal> {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Requirement::parse(l).ok_or_else(|| OsRefusal::failed(unreadable)))
        .collect()
}

impl Rpm {
    /// `rpm -qp --requires` of the staged bytes. They are measured again first: the proof names a hash, and these
    /// are the bytes of that hash.
    pub(crate) fn requirements_of(&self, staged: &Staged) -> Result<Vec<Requirement>, OsRefusal> {
        self.lines_of(staged, "--requires", "unreadable-requires")
    }

    /// `rpm -qp --provides` of the staged bytes, measured again the same way.
    pub(crate) fn provides_of(&self, staged: &Staged) -> Result<Vec<Requirement>, OsRefusal> {
        self.lines_of(staged, "--provides", "unreadable-provides")
    }

    /// The provides of the installed packages that provide `capability`, one line each, as `rpm` writes a
    /// dependency.
    pub(crate) fn versions_of(
        &self,
        capability: &Capability,
    ) -> Result<Vec<Requirement>, OsRefusal> {
        const LINE: &str = "[%{PROVIDENAME} %{PROVIDEFLAGS:depflags} %{PROVIDEVERSION}\\n]";
        let ended = self.ask(&[
            "-q",
            "--qf",
            LINE,
            "--whatprovides",
            "--",
            capability.as_str(),
        ])?;
        if ended.code != Some(0) {
            return Err(OsRefusal::failed(&format!("rpm: {}", ended.error_text())));
        }
        parsed(&ended.out, "unreadable-provides")
    }

    fn lines_of(
        &self,
        staged: &Staged,
        question: &str,
        unreadable: &str,
    ) -> Result<Vec<Requirement>, OsRefusal> {
        if &digest_of(staged.bytes()) != staged.digest() {
            return Err(OsRefusal::failed("bytes-not-the-verified-file"));
        }
        let file = PrivateFile::write(self.dir(), "rpm", staged.bytes())
            .map_err(|e| OsRefusal::failed(&e.to_string()))?;
        let path = file
            .path()
            .to_str()
            .ok_or_else(|| OsRefusal::failed("path-not-utf8"))?;
        let ended = self.ask(&["-qp", "--nomanifest", question, "--", path])?;
        if ended.code != Some(0) {
            return Err(OsRefusal::failed(&format!("rpm: {}", ended.error_text())));
        }
        parsed(&ended.out, unreadable)
    }

    /// `rpm -q --whatprovides`: missing only when `rpm` says so in its own words and reports no error beside it.
    pub(crate) fn provision_of(&self, capability: &Capability) -> Result<Provision, OsRefusal> {
        let ended = self.ask(&["-q", "--whatprovides", "--", capability.as_str()])?;
        let said = format!("no package provides {}", capability.as_str());
        match ended.code {
            Some(0) if !ended.out.trim().is_empty() => Ok(Provision::Provided),
            Some(1) if ended.out.trim_end() == said && !ended.error_text().contains("error:") => {
                Ok(Provision::Missing)
            }
            _ => Err(OsRefusal::failed(&format!("rpm: {}", ended.error_text()))),
        }
    }
}
