//! The family Linux: the parts of this crate under ONE name, for the picker of `fs-kernel-os`.
//!
//! Pattern: Composite (the family holds its parts: the Unix socket way, the places, the process list, the elevation) + Template
//! (`OsFamily`: a part this family does not bring is declared away, fail closed). The package kinds (`rpm`, `deb`, `tar-gz`) are NOT parts of this
//! family: they are `PackageSystem` kinds, one per package system. A DISTRIBUTION is data (a profile that maps `os-release.id` /
//! `id-like` to a package system through [`distro_fits`]), never a kind and never a family; `tar-gz` fits every Linux host. A
//! sub-family is named for its package system (`linux-rpm`, `linux-deb`), never for a distro.

use std::sync::Arc;

use fs_kernel_os::link::Way;
use fs_kernel_os::{FamilyName, Fit, Host, Offered, OsFamily, Places, Privilege, Processes};
use fs_kernel_types::contract_name::CheckedName;

use crate::link::UnixWay;
use crate::places::LinuxPlaces;
use crate::privilege::Pkexec;
use crate::processes::LinuxProcesses;

/// The name of this family.
pub const NAME: &str = "linux";

/// Pattern: Composite - the family Linux: fits the Linux triplets only. Android is NOT this family (no polkit, other places): it needs
/// a family of its own, and until then nothing fits it (fail closed).
pub struct LinuxFamily {
    name: FamilyName,
    parents: Vec<Arc<dyn OsFamily>>,
    way: UnixWay,
    places: LinuxPlaces,
    processes: LinuxProcesses,
    privilege: Pkexec,
}

impl LinuxFamily {
    /// The family Linux with the parts of this crate.
    ///
    /// # Panics
    /// Never: the name is a constant of this crate that is a valid family name.
    #[must_use]
    pub fn new() -> Self {
        Self {
            name: FamilyName::parse(NAME).expect("a constant of this crate is a valid family name"),
            parents: Vec::new(),
            way: UnixWay,
            places: LinuxPlaces::new(),
            processes: LinuxProcesses,
            privilege: Pkexec::default(),
        }
    }
}

impl Default for LinuxFamily {
    fn default() -> Self {
        Self::new()
    }
}

impl OsFamily for LinuxFamily {
    fn name(&self) -> &FamilyName {
        &self.name
    }

    fn parents(&self) -> &[Arc<dyn OsFamily>] {
        &self.parents
    }

    fn fits(&self, host: &Host) -> Fit {
        let triplet = host.triplet.as_str();
        if triplet.contains("-linux") && !triplet.contains("-android") {
            Fit::Yes
        } else {
            Fit::No
        }
    }

    fn privilege(&self) -> Offered<'_, dyn Privilege> {
        Offered::Here(&self.privilege)
    }

    fn places(&self) -> Offered<'_, dyn Places> {
        Offered::Here(&self.places)
    }

    fn processes(&self) -> Offered<'_, dyn Processes> {
        Offered::Here(&self.processes)
    }

    fn link(&self) -> Offered<'_, dyn Way> {
        Offered::Here(&self.way)
    }
}

/// Whether the host is one of `words` (the `ID` of os-release, or a word of `ID_LIKE`): the ONE reader of the two facts for the
/// profiles that map a distro to a package system, so a derived distro fits its parent's words and nothing reads the facts its own way. Exact words only, never a part of one (`debian` does not fit `debian-like`); one pair of quotes around a word (`ID_LIKE="rhel fedora"` read by a producer that kept them) is stripped HERE, in this one reader. The PRODUCER of the two facts is not this crate: it must be the root-owned `/etc/os-release` or `/usr/lib/os-release` read through the trusted path, never the environment or a file of the user (card).
#[must_use]
pub fn distro_fits(host: &Host, words: &[&str]) -> Fit {
    let word_of = |fact: &str| -> Vec<&str> {
        host.facts
            .iter()
            .filter(|f| f.name == fact)
            .flat_map(|f| f.text.split_whitespace())
            .map(|w| w.trim_matches(|c| c == '"' || c == '\''))
            .collect()
    };
    let id = word_of("os-release.id");
    let like = word_of("os-release.id-like");
    if id.iter().chain(like.iter()).any(|w| words.contains(w)) {
        Fit::Yes
    } else {
        Fit::No
    }
}
