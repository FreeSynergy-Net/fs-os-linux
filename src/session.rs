//! The session person of this process: who the account list says the effective user is (never `$HOME` or `$USER`). Shared by `places`
//! (the person folders) and `processes` (a program starts only as that person), so a read-only consumer of the places does not carry the
//! starting of programs.
//!
//! Pattern: Strategy support (the facts of the user database, one reader).

use std::fs;

use fs_kernel_os::{OsRefusal, SessionPerson};
use fs_kernel_types::contract_name::CheckedName as _;

/// The name of user `uid` in the text of a passwd file (`name:x:uid:gid:...`); the first entry wins, as in the system.
fn passwd_name(passwd: &str, uid: u32) -> Option<String> {
    let want = uid.to_string();
    passwd.lines().find_map(|line| {
        let mut f = line.split(':');
        let name = f.next()?;
        (f.nth(1)? == want && !name.is_empty() && !name.starts_with('#')).then(|| name.to_owned())
    })
}

/// The person this process runs as: the account name of the effective user id in the user database (never `$HOME` or `$USER`).
///
/// # Errors
/// This process is root (nobody starts a program as root), or the user database cannot say.
pub fn session_person() -> Result<SessionPerson, OsRefusal> {
    let uid = rustix::process::geteuid();
    if uid.is_root() {
        return Err(OsRefusal::forbidden(
            "a program never starts as root; this process is root",
        ));
    }
    let passwd = fs::read_to_string("/etc/passwd")
        .map_err(|_| OsRefusal::cannot_prove("the account list cannot be read"))?;
    let name = passwd_name(&passwd, uid.as_raw())
        .ok_or_else(|| OsRefusal::cannot_prove("this user has no account entry"))?;
    SessionPerson::parse(&name)
        .map_err(|_| OsRefusal::cannot_prove("the account name is not a plain name"))
}

/// Whether `person` is the user this process runs as, and not root. Anything else is refused: nobody starts a program as another person.
pub(crate) fn is_this_person(person: &SessionPerson) -> Result<(), OsRefusal> {
    let uid = rustix::process::geteuid();
    if uid.is_root() {
        return Err(OsRefusal::forbidden(
            "a program never starts as root; this process is root",
        ));
    }
    let passwd = fs::read_to_string("/etc/passwd")
        .map_err(|_| OsRefusal::cannot_prove("the account list cannot be read"))?;
    match passwd_name(&passwd, uid.as_raw()) {
        Some(name) if name == person.as_str() => Ok(()),
        Some(_) => Err(OsRefusal::forbidden(
            "a program starts only as the person this process runs as",
        )),
        None => Err(OsRefusal::cannot_prove("this user has no account entry")),
    }
}
