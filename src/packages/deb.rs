//! The package system `deb` (dpkg plus apt-get). Pattern: Strategy ([`Deb`] IS a `fs_core_os::PackageSystem`, named `deb`).
//!
//! One responsibility: the format. Ask `dpkg` what is installed, what a file holds and which package a path belongs to, hand the file to
//! `apt-get`, remove a package again. The person confirms root themselves: the one elevated command of a write step goes through the
//! `RootRun` the rules around a package system hand in (`fs_core_os::Native`), the host's `Privilege` asks, we never see a password.
//! `apt-get` is proved a tool of the node before every elevated run and every argument of that run is typed. No catalog, no signature
//! decision, no commands on the PATH, no menu entries.

mod flags;
mod list;
mod object;
mod read;
mod tool;
mod waiting;

pub use object::Deb;

#[cfg(all(test, fs_os_fake))]
mod test_kit;
#[cfg(all(test, fs_os_fake))]
mod tests;
#[cfg(all(test, fs_os_fake))]
mod tests_list;
#[cfg(all(test, fs_os_fake))]
mod tests_security;
