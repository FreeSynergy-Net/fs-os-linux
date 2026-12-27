//! The package systems of Linux: each one a kind of `fs_kernel_os::PackageSystem` behind a feature of its own.
//!
//! Pattern: Strategy (one module per package system). A kind installs, asks and removes; reading or writing the package FILE is
//! the matching format crate (`fs-format-rpm`, `fs-format-targz`; the kind `deb` still reads with `dpkg-deb -f` until `fs-format-deb` has a reader), never this module. Elevation goes only through the `RootRun` the rules
//! around a package system hand in (`fs_kernel_os::Native`), with typed arguments (`fs_kernel_os::Argument`); the kind `tar-gz` writes
//! below the person's own tree and never elevates.

#[cfg(feature = "deb")]
pub mod deb;
#[cfg(feature = "rpm")]
pub mod rpm;
#[cfg(feature = "tar-gz")]
pub mod tar_gz;

/// The VERSION part only (rpm's `%{VERSION}`, dpkg's upstream version): never version-release (`1.0.0-3` would read as a pre-release).
/// The version a package tool of the system prints, as the generic `Version` of the core: a tilde (`0.1.0~rc.6`, the pre-release mark of
/// `dpkg` and `rpm`) is read as the dash of a pre-release (`0.1.0-rc.6`); a text that is no such version is `None`, never a guess.
#[cfg(any(feature = "deb", feature = "rpm"))]
pub(crate) fn version_of(text: &str) -> Option<fs_core_value::Version> {
    fs_core_value::Version::parse(&text.replace('~', "-")).ok()
}
