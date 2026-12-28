//! The package kind `deb`. Pattern: Strategy ([`Deb`] is a kind of `fs_core_os::PackageSystem`, name `deb`).
//!
//! One responsibility: the format. Ask `dpkg` what is installed, what a file holds and which package a path belongs to, hand
//! the file to `apt-get`, remove a package again. The person confirms root themselves; we never see a password. The rules around a
//! package system (the file is what was asked, it must have arrived, put back what was switched) are `Native` of the package port;
//! starting a program and the private file are `fs-lib-system-program`. No catalog, no signature decision (`apt-get` and `dpkg` check no signature of a local file: a staged file is acceptable ONLY as a `Staged` made after the signed offer was verified, so its integrity comes from the catalog signature and the digest bound inside `Staged`, never from `deb`; the signer of the `Staged` is that side's claim, the package tool pins no key here as `dnf` does for `rpm`, and a path a person picks never goes to `dpkg` or `apt-get`), no commands on the
//! PATH, no menu entries. Moved from the crate `fs-module-packages-deb` of the module repo (one wave: the module keeps only the install plan
//! record). Written with AI help (Claude Sonnet 5.5).

mod flags;
mod kind;
mod read;
mod tool;
mod waiting;

pub use kind::Deb;

#[cfg(all(test, unix, fs_core_os_fake))]
mod test_kit;
#[cfg(all(test, unix, fs_core_os_fake))]
mod tests;
#[cfg(all(test, unix, fs_core_os_fake))]
mod tests_security;
