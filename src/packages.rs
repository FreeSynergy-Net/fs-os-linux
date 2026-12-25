//! The package systems of Linux: each one a kind of `fs_kernel_os::PackageSystem` behind a feature of its own.
//!
//! Pattern: Strategy (one module per package system). A kind installs, asks and removes; reading or writing the package FILE is
//! the matching format crate (`fs-format-rpm`, `fs-format-targz`), never this module. Elevation goes only through the `RootRun` the rules
//! around a package system hand in (`fs_kernel_os::Native`), with typed arguments (`fs_kernel_os::Argument`); the kind `tar-gz` writes
//! below the person's own tree and never elevates.

#[cfg(feature = "rpm")]
pub mod rpm;
#[cfg(feature = "tar-gz")]
pub mod tar_gz;
