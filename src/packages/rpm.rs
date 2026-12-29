//! The package system `rpm` (rpm plus dnf). Pattern: Strategy ([`Rpm`] IS a `fs_core_os::PackageSystem`, named `rpm`).
//!
//! One responsibility: driving the system's `rpm` and `dnf`. Ask `rpm` what is installed (one call for many names), where a package
//! came from, what a file holds and which package a path belongs to, hand the file to `dnf`, remove a package again. The person
//! confirms root themselves: the one elevated command of a write step goes through the `RootRun` of the rules around a package system
//! (`fs_core_os::Native`), the host's `Privilege` asks, we never see a password. `dnf` is proved a tool of the system
//! (`fs_core_os::trust_system_tool`, the closed list of this family) before every elevated run, and every argument of that run is
//! typed (`fs_core_os::Argument`: a compiled-in word, a package name or a file of the private place, never free text). Every
//! package name and path handed to `rpm` or `dnf` comes after `--`. What a package command means (door, proof, way back, the file is
//! what was asked) is `fs_core_os::Native` and `fs-module-packages`; starting a program and the private file are
//! `fs-lib-system-program`. No catalog, no signature decision, no commands on the PATH, no menu entries.

mod answers;
mod capability;
mod dnf;
mod launchable;
mod list;
mod object;
mod origin;
mod prepared;
mod requires;
mod system;
mod work;

pub use capability::{Capability, Expression, Provision, Relation, RequiredVersion, Requirement};
pub use object::Rpm;
pub use requires::Requirements;

#[cfg(all(test, fs_os_fake))]
mod test_kit;
#[cfg(all(test, fs_os_fake))]
mod test_stage;
#[cfg(all(test, fs_os_fake))]
mod tests_arguments;
#[cfg(all(test, fs_os_fake))]
mod tests_facts;
#[cfg(all(test, fs_os_fake))]
mod tests_install;
#[cfg(all(test, fs_os_fake))]
mod tests_launchable;
#[cfg(all(test, fs_os_fake))]
mod tests_list;
#[cfg(all(test, fs_os_fake))]
mod tests_origin;
#[cfg(all(test, fs_os_fake))]
mod tests_origin_real;
#[cfg(all(test, fs_os_fake))]
mod tests_requires;
#[cfg(all(test, fs_os_fake))]
mod tests_same_bytes;
#[cfg(all(test, fs_os_fake))]
mod tests_seal;
#[cfg(all(test, fs_os_fake))]
mod tests_state;
#[cfg(all(test, fs_os_fake))]
mod tests_work;
