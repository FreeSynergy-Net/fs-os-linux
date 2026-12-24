//! The facts of a repo file as values: the limits of a read, one repository, its urls, what was ignored and why. Every value is text or a
//! flag the file said; nothing is looked up. A credential is never held.
//!
//! Pattern: Value Object (plain facts, one canonical text for a watch).

use super::redact::redacted;

/// The limits of one read, as DATA (the defaults are the cut of 24.12.): the size of one file, the number of files, and the one owner a repo
/// file may have (`0`, root: what dnf itself trusts). The owner has NO public way to change it outside the feature `fake` (the root floor
/// is in the code: a program cannot make a user's own file a system repo file, card K1 of Advisor4); a test of this crate's consumers
/// says a user through [`Limits::owned_by`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes of one file; a bigger file is ignored.
    pub max_file_bytes: u64,
    /// The most files read; the rest is ignored with one notice.
    pub max_files: usize,
    /// The only owner a file may have: root, unless a test says otherwise (feature `fake`).
    pub(super) owner: u32,
}

impl Limits {
    /// These limits, but the one owner a file may have is `uid` (a test makes its own files; never in a release tree).
    #[cfg(any(test, feature = "fake"))]
    #[must_use]
    pub const fn owned_by(mut self, uid: u32) -> Self {
        self.owner = uid;
        self
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 64 * 1024,
            max_files: 256,
            owner: 0,
        }
    }
}

/// One repository as the file says it. Every value is text or a flag the file said; nothing is looked up.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DnfRepo {
    /// The file the section is in (its name only).
    pub file: String,
    /// The section name, `[id]`.
    pub id: String,
    /// `name=`.
    pub name: Option<String>,
    /// `baseurl=` (several), `metalink=` and `mirrorlist=` as TEXT, variables unexpanded. AS WRITTEN: a `user:pass@` in a url is still there, so
    /// the mapping of the package kind must drop it, and nothing may show this value raw (its `Debug` hides it).
    pub urls: Vec<SourceUrl>,
    /// `enabled=`; absent = enabled (dnf's default), a value that is no flag = not enabled.
    pub enabled: bool,
    /// `gpgcheck=`; `None` when the file does not say, a value that is no flag = `Some(false)`.
    pub signature_check: Option<bool>,
    /// `repo_gpgcheck=`; same rule.
    pub metadata_signature_check: Option<bool>,
    /// `gpgkey=` (several): REFERENCES (a URL or a path as text): never imported, never trusted.
    pub keys: Vec<String>,
    /// Every other key, in the file's order, as text (never executed). A key of [`SECRET_KEYS`] is NOT here (its value is never held).
    pub other: Vec<(String, String)>,
    /// The file names a credential (a key of [`SECRET_KEYS`]); its value was dropped at the read, only the fact is kept.
    pub has_credentials: bool,
}

/// Which option a url came from: the catalog reads only some kinds as a source and must be able to say "not importable" for the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlKind {
    /// `baseurl=`: a plain repository address.
    Base,
    /// `metalink=`: a list of mirrors by a service.
    Metalink,
    /// `mirrorlist=`: a list of mirrors by a service.
    Mirrorlist,
}

/// One url of a repository with the kind of the option it was written in; the text is as written (see [`DnfRepo::urls`]).
#[derive(Clone, PartialEq, Eq)]
pub struct SourceUrl {
    /// The option.
    pub kind: UrlKind,
    /// The text, variables unexpanded, a `user:pass@` as written.
    pub text: String,
}

impl std::fmt::Debug for SourceUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} {}", self.kind, redacted(&self.text))
    }
}

/// The dnf options that carry a secret: their values are dropped when the file is read, never held, never shown.
pub const SECRET_KEYS: &[&str] = &[
    "username",
    "password",
    "proxy_username",
    "proxy_password",
    "sslclientkey",
];

/// Why a file, a line or a section was not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ignored {
    /// A link (the folder entry is not followed).
    Link,
    /// Not a regular file (a folder, a pipe, a device).
    NotARegularFile,
    /// Bigger than `Limits::max_file_bytes`.
    TooBig,
    /// Not owned by the allowed owner.
    WrongOwner,
    /// Writable by group or others.
    WritableByOthers,
    /// The file could not be opened or read.
    Unreadable,
    /// More files than `Limits::max_files`.
    TooManyFiles,
    /// A line with a control character, a key before any section, or a line that is no `key=value`.
    BadLine,
    /// A section name that is no plain id.
    BadSectionName,
    /// A second section with an id that was already read (the first wins).
    DuplicateSection,
    /// A `*.repo` file name that is not UTF-8: dnf reads such a file, this reader does not (the name in the notice is lossy).
    NameNotUtf8,
}

/// One thing that was ignored, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The file name (never a path).
    pub file: String,
    /// Why.
    pub why: Ignored,
}

/// What a read found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnfSources {
    /// The repositories, in the order of the file names, then of the sections.
    pub repos: Vec<DnfRepo>,
    /// What was ignored.
    pub notices: Vec<Notice>,
}

impl DnfRepo {
    /// The facts that make a source "changed" for a watch, as ONE canonical text: id, enabled, signature checks, the urls with their kinds and the
    /// key references, in the file's order, each part separated by a control-free delimiter. The same file gives the same text; the caller hashes
    /// it (this crate holds no hash, and the text carries no credential: credentials were dropped at the read, a `user:pass@` of a url is cut here).
    #[must_use]
    pub fn change_key(&self) -> String {
        use std::fmt::Write as _;
        let mut out = format!(
            "id={}|enabled={}|gpgcheck={:?}|repo_gpgcheck={:?}",
            self.id, self.enabled, self.signature_check, self.metadata_signature_check
        );
        for url in &self.urls {
            let _ = write!(out, "|url:{:?}={}", url.kind, redacted(&url.text));
        }
        for key in &self.keys {
            let _ = write!(out, "|key={key}");
        }
        out
    }
}

impl std::fmt::Debug for DnfRepo {
    /// Without a secret: the urls are shown with any `user:pass@` removed (the type is a fact of a file, never to be shown raw).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DnfRepo")
            .field("file", &self.file)
            .field("id", &self.id)
            .field("name", &self.name)
            .field("urls", &self.urls)
            .field("enabled", &self.enabled)
            .field("signature_check", &self.signature_check)
            .field("metadata_signature_check", &self.metadata_signature_check)
            .field("keys", &self.keys)
            .field("other", &self.other)
            .field("has_credentials", &self.has_credentials)
            .finish()
    }
}
