//! The package systems of Linux: each one a kind of `fs_os_contract::PackageSystem` behind a feature of its own.
//!
//! Pattern: Strategy (one module per package system). A kind installs, asks and removes; reading or writing the package FILE is
//! the matching format crate (`fs-format-rpm`), never this module. Elevation goes only through the `RootRun` the rules around a
//! package system hand in (`fs_os_contract::Native`), with typed arguments (`fs_os_contract::Argument`).

#[cfg(feature = "rpm")]
pub mod rpm;

#[cfg(feature = "deb")]
pub mod deb;
