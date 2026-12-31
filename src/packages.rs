//! The package systems of Linux: each one a kind of `fs_core_os::PackageSystem` behind a feature of its own.
//!
//! Pattern: Strategy (one module per package system). A kind asks the system and answers typed plan steps (`fs_core_os::PlanStep`);
//! reading or writing the package FILE is the matching format crate (`fs-format-rpm`), never this module. Nothing here runs a command
//! as root: the run lives only in the install helper (`crate::helper`), which reads a signed plan.

#[cfg(feature = "rpm")]
pub mod rpm;

#[cfg(feature = "deb")]
pub mod deb;
