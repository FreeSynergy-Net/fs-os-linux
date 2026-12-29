//! Pattern: Adapter - what `rpm -qa` says of every installed package, read into the `InstalledList` of the contract (the word
//! `package.list`).
//!
//! ONE `rpm -qa` call names every package (`name|version`, as the person, never elevated); the origins come from the same constant
//! number of `rpm -q` calls as for the batch question, in chunks so that no command line grows with the system. The text of the OS is
//! untrusted: a line that is not exactly `name|version` with a name the contract accepts refuses the WHOLE list (never cut, never
//! cleaned into another name), and a list over `MAX_LISTED` records is refused before it is parsed. A name with several instances
//! (a kernel, `gpg-pubkey`) is ONE record whose version is not named: the same rule as the single question (`Presence::Unknown`).

use std::collections::BTreeMap;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::{InstalledList, InstalledPackage, MAX_LISTED, Origin, OsRefusal};

use crate::packages::rpm::dnf::succeeded;
use crate::packages::rpm::object::{NAME_AND_VERSION, Rpm};

/// The most names one `rpm -q` command line carries (the limit of a command line is far above: about 20 bytes a name).
const CHUNK: usize = 400;

/// The records of `out`: one name with its version, `None` when the name has more than one instance. Refuses the whole answer on any
/// line that is not exactly `name|version`, on a name the contract refuses, and on more lines than `MAX_LISTED`.
pub(crate) fn read(out: &str) -> Result<Vec<(PackageName, Option<String>)>, OsRefusal> {
    let unreadable = || OsRefusal::failed("rpm: the list of installed packages is not readable");
    if out.lines().count() > MAX_LISTED.saturating_add(1) {
        return Err(OsRefusal::cannot_prove(
            "the list of installed packages is longer than the bound",
        ));
    }
    let mut seen: BTreeMap<&str, Option<String>> = BTreeMap::new();
    for line in out.lines() {
        let (name, version) = line.split_once('|').ok_or_else(unreadable)?;
        seen.entry(name)
            .and_modify(|held| *held = None)
            .or_insert_with(|| Some(version.trim().to_owned()));
    }
    seen.into_iter()
        .map(|(name, version)| Ok((PackageName::parse(name).map_err(|_| unreadable())?, version)))
        .collect()
}

impl Rpm {
    /// Every installed package with the origin its header claims (`rpm -qa`, as the person).
    ///
    /// # Errors
    /// `rpm` cannot be asked or ended with an error, the answer does not read exactly, or it is over the bound.
    pub(crate) fn installed_list(&self) -> Result<InstalledList, OsRefusal> {
        let ended = self.ask(&["-qa", "--qf", NAME_AND_VERSION])?;
        succeeded("rpm", &ended)?;
        let found = read(&ended.out)?;
        let mut records = Vec::with_capacity(found.len());
        for chunk in found.chunks(CHUNK) {
            let names: Vec<&PackageName> = chunk.iter().map(|(name, _)| name).collect();
            let origins = self.origins(&names);
            for ((name, version), origin) in chunk.iter().zip(origins) {
                let origin: Origin = origin?;
                records.push(InstalledPackage::new(
                    name.clone(),
                    version.as_deref().unwrap_or(""),
                    origin,
                    Vec::new(),
                )?);
            }
        }
        InstalledList::new(records)
    }
}
