//! The package sources of a dnf system, READ ONLY: the `*.repo` files of one folder, as facts.
//!
//! Pattern: Specification (the format of dnf's repo files) + Gate (the safe read). The installer never parses system files itself: this module
//! reads them and says what it found and what it ignored, and why. Nothing is written, fetched, expanded or executed: a value is TEXT
//! (`$releasever` stays `$releasever`), a `gpgkey` is a REFERENCE (a fact, never trust, never imported), and a file that is not what a system
//! repo file is (a link, too big, not owned by the allowed owner, writable by group or others, no regular file) is ignored WITH a notice.
//!
//! The folder is a Place of the family (an [`Anchor`]); each file is opened by DESCRIPTOR from the opened folder with `O_NOFOLLOW`, and every
//! fact (type, owner, mode, size) is read from that descriptor, so what is checked is the file that is read.

mod facts;
mod parse;
mod read;
mod redact;
#[cfg(test)]
mod tests;

pub use facts::{DnfRepo, DnfSources, Ignored, Limits, Notice, SECRET_KEYS, SourceUrl, UrlKind};
pub use read::{read_dnf_sources, read_dnf_sources_with};
