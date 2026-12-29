//! Pattern: Specification - how to read the plain answers of `rpm -q` for several names at once: the version of exactly each name, and
//! the sentence "not installed".
//!
//! ONE `rpm -q` call names every package (`rpm -q --qf ... -- a b c`): a package that is installed prints `name|version`, one that
//! is not prints `package <name> is not installed` and the exit code is 1. Every line is read; what is not one of the two forms, or an
//! exit code that is not 0 or 1, makes the answer unclear for EVERY name: never a guess.

use std::collections::{BTreeMap, BTreeSet};

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_lib_system_program::Ended;
use fs_os_contract::{OsRefusal, Presence};

/// The sentence of `rpm` for a name that is not installed (it is started with `LC_ALL=C`).
fn not_installed(line: &str) -> Option<&str> {
    line.strip_prefix("package ")?
        .strip_suffix(" is not installed")
}

/// What the answer `ended` says of each of `names`, in order. Nothing is there only when `rpm` says so in its own words and
/// reports no error beside it: exit code 1 alone also ends a broken query.
pub(crate) fn states(ended: &Ended, names: &[PackageName]) -> Vec<Result<Presence, OsRefusal>> {
    let unclear = || OsRefusal::failed(&format!("rpm: {}", ended.error_text()));
    let all_unclear = || names.iter().map(|_| Err(unclear())).collect();
    let mut versions: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut absent: BTreeSet<&str> = BTreeSet::new();
    for line in ended.out.lines() {
        if let Some((name, version)) = line.split_once('|') {
            versions.entry(name).or_default().push(version.trim());
        } else if let Some(name) = not_installed(line) {
            absent.insert(name);
        } else {
            return all_unclear();
        }
    }
    let readable = match ended.code {
        Some(0) => absent.is_empty(),
        Some(1) => !absent.is_empty() && !ended.error_text().contains("error:"),
        _ => false,
    };
    if !readable {
        return all_unclear();
    }
    names
        .iter()
        .map(
            |name| match (versions.get(name.as_str()), absent.contains(name.as_str())) {
                (None, true) => Ok(Presence::Absent),
                (Some(found), false) => match found.as_slice() {
                    [one] => Ok(Presence::present(one)),
                    _ => Ok(Presence::Unknown),
                },
                _ => Err(unclear()),
            },
        )
        .collect()
}
