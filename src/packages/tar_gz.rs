//! The package system `tar-gz`: the install of a `.tar.gz` below the person's own tree. Pattern: Strategy ([`TarGz`] IS a
//! `fs_module_packages_system::PackageSystem`, named `tar-gz`).
//!
//! One responsibility: putting the bytes of a verified archive on the disk and taking them off again. The archive is read in memory by
//! the format crate `fs-format-targz` (`fs_format_targz::read`: bounded, links and paths that leave the archive refused, nothing
//! written); the folders and files are written HERE. The rules of the disk stay in this module: a folder gets the default of the system,
//! a file gets `755` when the archive says it can be run and `644` otherwise, never the modes of the archive, and no path leaves the
//! install tree. The list of the files put there (the ledger, the manifest store), the check against that list, the owner of a path and the
//! removal are this module's too. An install without a list of its files is refused, never repaired afterwards.
//!
//! This kind NEVER elevates: it writes below the person's own tree, so no `ElevatedRun` exists here and the typed-arguments gate does not
//! apply. No catalog, no signature decision, no commands on the PATH, no menu entries. The rules around a package system (the file is
//! what was asked, it must have arrived, put back what was switched) are `fs_module_packages_system::Native`; the command door is the module's.
#![allow(clippy::result_large_err)] // the refusal of the contract, returned as it is

mod facts;
mod files;
mod install;
mod judge;
mod launch;
mod ledger;
mod manifest;
mod object;
mod owner;
mod platform;
mod remove;
mod system;
mod verify;
mod write;

pub use files::{collect, record_install};
pub use manifest::{FileRecord, Manifest, ManifestStore, StoreError};
pub use object::TarGz;
pub use owner::{Owner, owner};
pub use remove::{RemoveError, RunningCheck, remove};
pub use verify::{Report, Verdict, verify};

#[cfg(test)]
mod test_kit;
#[cfg(test)]
mod tests_cancel;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_hostile;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_manifest;
#[cfg(test)]
mod tests_refused;
#[cfg(test)]
mod tests_remove;
