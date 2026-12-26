//! The package system `rpm` (rpm plus dnf). Pattern: Strategy ([`Rpm`] IS a `fs_module_packages_system::PackageSystem`, named `rpm`).
//!
//! One responsibility: driving the system's `rpm` and `dnf`. Ask `rpm` what is installed (one call for many names), where a package
//! came from, what a file holds and which package a path belongs to, hand the file to `dnf`, remove a package again. The person
//! confirms root themselves: the one elevated command of a write step goes through the `RootRun` of the rules around a package system
//! (`fs_module_packages_system::Native`), the host's `Privilege` asks, we never see a password. `dnf` is proved a tool of the system
//! (`fs_module_packages_system::trust_system_tool`, the closed list of this family) before every elevated run, and every argument of that run is
//! typed (`fs_module_packages_system::Argument`: a compiled-in word, a package name or a file of the private place, never free text). Every
//! package name and path handed to `rpm` or `dnf` comes after `--`. What a package command means (door, proof, way back, the file is
//! what was asked) is `fs_module_packages_system::Native` and `fs-module-packages`; starting a program and the private file are
//! `fs-lib-system-program`. No catalog, no signature decision, no commands on the PATH, no menu entries.

mod answers;
mod capability;
mod dnf;
mod launchable;
mod object;
mod origin;
mod prepared;
mod requires;
mod system;
mod work;

pub use capability::{Capability, Expression, Provision, Relation, RequiredVersion, Requirement};
pub use object::Rpm;
pub use requires::Requirements;

#[cfg(test)]
mod test_kit;
#[cfg(test)]
mod test_stage;
#[cfg(test)]
mod tests_arguments;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_launchable;
#[cfg(test)]
mod tests_origin;
#[cfg(test)]
mod tests_origin_real;
#[cfg(test)]
mod tests_requires;
#[cfg(test)]
mod tests_same_bytes;
#[cfg(test)]
mod tests_seal;
#[cfg(test)]
mod tests_state;
#[cfg(test)]
mod tests_work;
