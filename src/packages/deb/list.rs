//! Pattern: Adapter - what `dpkg-query -W` says of every installed package, read into the `InstalledList` of the contract (the word
//! `package.list`).
//!
//! ONE `dpkg-query` call, as the person, never elevated: `status|name|upstream-version`. Only a status `ii` is installed (`rc`, a package
//! removed with its configuration left, is not). The origin is NOT read for a deb package here (the system gives no signature claim
//! of an installed package that this kind reads): every record says `Origin::Unknown`, which the host treats as not ours. Untrusted
//! text: a line that is not exactly three fields, or a name the contract refuses, refuses the WHOLE list; a list over `MAX_LISTED` is
//! refused before it is parsed. A name that is installed for two architectures is ONE record without a version.

use std::collections::BTreeMap;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::{
    InstalledList, InstalledPackage, MAX_LISTED, Origin, OsRefusal as Refusal, Reach,
};

use crate::packages::deb::object::{Deb, QUERY, failed};

/// The format of the answer: status, name and upstream version, one line per package.
pub(crate) const FORMAT: &str = "-f=${db:Status-Abbrev}|${Package}|${source:Upstream-Version}\n";

/// The records of `out`: name with version, `None` when the name is there twice. Refuses the whole answer on a line that does not
/// read exactly, on a name the contract refuses and on more lines than `MAX_LISTED`.
pub(crate) fn read(out: &str) -> Result<Vec<(PackageName, Option<String>)>, Refusal> {
    let unreadable = || failed("dpkg-query: the list of installed packages is not readable");
    if out.lines().count() > MAX_LISTED.saturating_add(1) {
        return Err(Refusal::cannot_prove(
            "the list of installed packages is longer than the bound",
        ));
    }
    let mut seen: BTreeMap<&str, Option<String>> = BTreeMap::new();
    for line in out.lines() {
        let mut fields = line.splitn(3, '|');
        let (Some(status), Some(name), Some(version)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(unreadable());
        };
        if status.chars().nth(1) != Some('i') {
            continue;
        }
        seen.entry(name)
            .and_modify(|held| *held = None)
            .or_insert_with(|| Some(version.trim().to_owned()));
    }
    seen.into_iter()
        .map(|(name, version)| Ok((PackageName::parse(name).map_err(|_| unreadable())?, version)))
        .collect()
}

impl Deb {
    /// Every installed package (`dpkg-query -W`, as the person), each with an unknown origin.
    ///
    /// # Errors
    /// `dpkg-query` cannot be asked or ended with an error, the answer does not read exactly, or it is over the bound.
    pub(crate) fn installed_list(&self) -> Result<InstalledList, Refusal> {
        let ended = self.ask(QUERY, &["-W", FORMAT])?;
        if ended.code != Some(0) {
            return Err(failed(&format!("dpkg-query: {}", ended.error_text())));
        }
        let records = read(&ended.out)?
            .into_iter()
            .map(|(name, version)| {
                InstalledPackage::new(
                    name,
                    version.as_deref().unwrap_or(""),
                    Origin::Unknown,
                    Vec::new(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        InstalledList::new(records)
    }

    /// `dpkg-query` lists everything of the system, as the person, without a password.
    pub(crate) const fn list_reach() -> Reach {
        Reach::All
    }
}
