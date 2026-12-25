//! The package system `deb` (dpkg plus apt-get). Pattern: Strategy ([`Deb`] IS a `fs_kernel_os::PackageSystem`, named `deb`).
//!
//! One responsibility: driving the system's `dpkg`, `dpkg-query`, `dpkg-deb` and `apt-get`. Ask `dpkg-query` what is installed (the
//! system owns the files of a deb: this kind keeps no list of its own and adopts nothing), ask which package a path belongs to, read
//! name and version of a file, hand the file to `apt-get`, remove a package again. The person confirms root themselves: the one
//! elevated command of a write step goes through the `RootRun` of the rules around a package system (`fs_kernel_os::Native`), the
//! host's `Privilege` asks, we never see a password. `apt-get` is proved a tool of the system (`fs_kernel_os::trust_system_tool`, the
//! closed list of this family) before every elevated run, and every argument of that run is typed (`fs_kernel_os::Argument`: a
//! compiled-in word, a package name or a file of the private place, never free text). Every package name and path handed to a tool
//! comes after `--`. What a package command means (door, proof, way back, the file is what was asked) is `fs_kernel_os::Native` and
//! `fs-module-packages`; starting a program and the private file are `fs-lib-system-program`.
//!
//! Reading the FILE is an interim reader: `dpkg-deb -f <file> Package Version`, run as the person (never elevated) on the private copy
//! of the checked bytes. The reader of the format crate (`fs-format-deb`) replaces it once it exists (card in the CHECKLIST).
//! No catalog, no signature decision, no commands on the PATH, no menu entries.

mod apt;
mod control;
mod object;
mod prepared;
mod system;

pub use object::Deb;

#[cfg(test)]
mod test_kit;
#[cfg(test)]
mod test_root;
#[cfg(test)]
mod test_stage;
#[cfg(test)]
mod tests_arguments;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_refused;
#[cfg(test)]
mod tests_same_bytes;
