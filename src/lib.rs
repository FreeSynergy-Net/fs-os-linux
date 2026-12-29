//! FreeSynergy OS object for Linux (and Android): the POSIX defaults behind the shared traits of `fs-kernel-os`. The identity readers (`SO_PEERCRED`) are in `fs_kernel_os::link` (sealed); this crate holds the way itself.
//!
//! Pattern: Strategy (one module per concern of the system; each implements a port of the kernel). Today: module [`link`] (the Unix socket as a
//! Way), behind the feature `link`. Later Linux code comes in as MODULES of this crate (`instances`, `places`, `packages` (today the kind `rpm`, feature `rpm`), `safe_open`), never as more
//! crates under other names (one repo per OS, one crate per OS repo).

// The Unix socket exists on Linux and Android only: elsewhere this crate is empty (the Windows OS object is `fs-os-windows`).
#![cfg(any(target_os = "linux", target_os = "android"))]

#[cfg(feature = "link")]
pub mod link;

pub mod tools;

#[cfg(any(feature = "privilege", feature = "processes"))]
mod identity;

#[cfg(feature = "privilege")]
pub mod privilege;

#[cfg(feature = "processes")]
pub mod processes;

#[cfg(feature = "running")]
pub mod process_query;

#[cfg(any(feature = "processes", feature = "places"))]
pub mod session;

#[cfg(feature = "places")]
pub mod places;

#[cfg(feature = "sources")]
pub mod repo_sources;

#[cfg(feature = "family")]
pub mod family;

#[cfg(any(feature = "rpm", feature = "deb"))]
pub mod packages;
