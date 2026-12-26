//! The package kind `deb`. Pattern: Strategy ([`Deb`] is a kind of `fs_module_packages_system::PackageSystem`, name `deb`).
//!
//! One responsibility: the format. Ask `dpkg` what is installed, what a file holds and which package a path belongs to, hand
//! the file to `apt-get`, remove a package again. The person confirms root themselves; we never see a password. The rules around a
//! package system (the file is what was asked, it must have arrived, put back what was switched) are `Native` of the package port;
//! starting a program and the private file are `fs-lib-system-program`. No catalog, no signature decision, no commands on the
//! PATH, no menu entries. Moved from the crate `fs-module-packages-deb` of the module repo (one wave: the module keeps its own values
//! only). Written with AI help (Claude Sonnet 5.5).

mod flags;
mod kind;
mod read;
mod tool;
mod waiting;

pub use kind::Deb;

#[cfg(all(test, unix))]
mod test_kit;
#[cfg(all(test, unix))]
mod tests;
#[cfg(all(test, unix))]
mod tests_security;
