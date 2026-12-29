//! FreeSynergy OS object for Linux (and Android): the package systems `rpm` and `deb`, the package sources, the process query and the elevation through polkit, all on the OS contract `fs-core-os`.
//!
//! Pattern: Strategy (one module per concern of the system; each implements a part or a kind of the contract). The Unix socket, the places, the node and the family picker live in `fs-os-unix-peer` (the `LinkPart`, the node of the Linux family); this crate holds only what is Linux package code, never more crates under other names (one repo per OS, one crate per OS repo).

// Linux and Android only: elsewhere this crate is empty (the Windows OS object is `fs-os-windows`).
#![cfg(any(target_os = "linux", target_os = "android"))]

pub mod tools;

#[cfg(feature = "helper")]
pub mod helper;

#[cfg(feature = "privilege")]
mod identity;

#[cfg(feature = "privilege")]
pub mod privilege;

#[cfg(feature = "running")]
pub mod process_query;

#[cfg(feature = "sources")]
pub mod repo_sources;

#[cfg(any(feature = "rpm", feature = "deb"))]
pub mod packages;
