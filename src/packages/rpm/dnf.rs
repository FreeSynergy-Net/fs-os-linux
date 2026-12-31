//! Pattern: Strategy - the questions to `rpmkeys` and the exit code of a program: the person's check that the pinned key is in the rpm db.
//!
//! No root command is built here: a write step is a typed `PlanStep` and the install helper builds the `dnf` command line from compiled
//! words (`crate::helper::argv`), with the key guards and `gpgcheck` on.

use fs_core_os::OsRefusal;
use fs_lib_system_program::Ended;

use crate::packages::rpm::object::{RPMKEYS, Rpm};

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
    /// `key-missing`: the key of the pin is not in the rpm db. Asked as the person (`rpmkeys --list`, no root); a step never
    /// imports a key, the person does it in one visible step. A db that cannot be asked also refuses.
    pub(crate) fn key_present(&self) -> Result<(), OsRefusal> {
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
}
