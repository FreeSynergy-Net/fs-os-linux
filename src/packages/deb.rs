//! The package system `deb` (dpkg plus apt-get). Pattern: Strategy ([`Deb`] IS a `fs_core_os::PackageSystem`, named `deb`).
//!
//! One responsibility: the format. Ask `dpkg` what is installed, what a file holds and which package a path belongs to. A write step is
//! refused in the first tag: `PlanSystem` has no `deb` (the helper verifies no signature of a deb at root), so no install or remove step of
//! `deb` is built. No catalog, no signature decision, no commands on the PATH, no menu entries.

mod list;
mod object;
mod read;
mod waiting;

pub use object::Deb;

#[cfg(all(test, fs_os_fake))]
mod test_kit;
#[cfg(all(test, fs_os_fake))]
mod tests;
#[cfg(all(test, fs_os_fake))]
mod tests_list;
