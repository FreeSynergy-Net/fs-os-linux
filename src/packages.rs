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
