//! The package sources of a dnf system, READ ONLY: the `*.repo` files of one folder, as facts.
//!
//! Pattern: Specification (the format of dnf's repo files) + Gate (the safe read). The installer never parses system files itself: this module
//! reads them and says what it found and what it ignored, and why. Nothing is written, fetched, expanded or executed: a value is TEXT
//! (`$releasever` stays `$releasever`), a `gpgkey` is a REFERENCE (a fact, never trust, never imported), and a file that is not what a system
//! repo file is (a link, too big, not owned by the allowed owner, writable by group or others, no regular file) is ignored WITH a notice.
//!
//! The folder is a Place of the family (an [`Anchor`]); each file is opened by DESCRIPTOR from the opened folder with `O_NOFOLLOW`, and every
//! fact (type, owner, mode, size) is read from that descriptor, so what is checked is the file that is read.

use std::fs::File;
use std::io::Read as _;
use std::os::fd::OwnedFd;

use fs_kernel_os::{Anchor, OsRefusal};
use rustix::fs::{Dir, Mode, OFlags};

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
    owner: u32,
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

/// Reads the repo files of `place` with the default limits (root-owned files only).
///
/// # Errors
/// The folder itself cannot be used: a link or a level that is not root's or is writable by others on its way, missing, no right. Nothing is known, the caller keeps what it had.
pub fn read_dnf_sources(place: &Anchor) -> Result<DnfSources, OsRefusal> {
    read_dnf_sources_with(place, Limits::default())
}

/// Reads the repo files of `place` with `limits`.
///
/// # Errors
/// The folder itself cannot be used (see [`read_dnf_sources`]); `limits.owner` is also the one non-root owner a level of the way may have.
pub fn read_dnf_sources_with(place: &Anchor, limits: Limits) -> Result<DnfSources, OsRefusal> {
    let walked = folder_is_root_only(place.path(), limits.owner)?;
    let folder = rustix::fs::open(
        place.path(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| OsRefusal::cannot_prove("the folder of the repository files cannot be opened"))?;
    // One look: the folder that was opened is the folder that was walked (a swap between the walk and the open is refused).
    same_folder(walked, &folder)?;
    let mut names = Vec::new();
    let mut skipped = Vec::new();
    let listing = Dir::read_from(&folder).map_err(|_| {
        OsRefusal::cannot_prove("the folder of the repository files cannot be listed")
    })?;
    for entry in listing.flatten() {
        let name = entry.file_name().to_bytes();
        if name.ends_with(b".repo") && !name.starts_with(b".") {
            match std::str::from_utf8(name) {
                Ok(text) => names.push(text.to_owned()),
                // Never skipped silently (A4 M1): the file exists, dnf would read it, this reader says it did not.
                Err(_) => skipped.push(Notice {
                    file: String::from_utf8_lossy(name).into_owned(),
                    why: Ignored::NameNotUtf8,
                }),
            }
        }
    }
    names.sort();
    let mut found = DnfSources {
        notices: skipped,
        ..DnfSources::default()
    };
    for (index, name) in names.iter().enumerate() {
        if index >= limits.max_files {
            found.notices.push(Notice {
                file: name.clone(),
                why: Ignored::TooManyFiles,
            });
            break;
        }
        match read_one(&folder, name, limits) {
            Ok(text) => parse(name, &text, &mut found),
            Err(why) => found.notices.push(Notice {
                file: name.clone(),
                why,
            }),
        }
    }
    Ok(found)
}

/// Every level of the folder, from the root, is a real folder (no link), owned by root or the one allowed owner, and not writable by group or
/// others: a root file in a folder somebody else can change is no root file (A4). The same walk as the kernel's proof of a system tool; the
/// kernel does not offer it as a function yet (card).
fn folder_is_root_only(path: &std::path::Path, owner: u32) -> Result<(u64, u64), OsRefusal> {
    use std::os::unix::fs::MetadataExt as _;
    let mut level = std::path::PathBuf::new();
    let mut last = None;
    for part in path.components() {
        level.push(part);
        let meta = std::fs::symlink_metadata(&level)
            .map_err(|_| OsRefusal::cannot_prove("a level of the folder cannot be looked at"))?;
        if meta.file_type().is_symlink() {
            return Err(OsRefusal::forbidden("a link lies on the way to the folder"));
        }
        if meta.uid() != 0 && meta.uid() != owner {
            return Err(OsRefusal::forbidden(
                "a level of the folder is not owned by root",
            ));
        }
        if meta.mode() & 0o022 != 0 {
            return Err(OsRefusal::forbidden(
                "a level of the folder is writable by others",
            ));
        }
        last = Some((meta.dev(), meta.ino()));
    }
    last.ok_or_else(|| OsRefusal::cannot_prove("the folder has no levels"))
}

/// The opened folder is the one the walk read (device and inode of the descriptor).
fn same_folder(walked: (u64, u64), folder: &OwnedFd) -> Result<(), OsRefusal> {
    let meta = rustix::fs::fstat(folder)
        .map_err(|_| OsRefusal::cannot_prove("the opened folder cannot be looked at"))?;
    if (meta.st_dev, meta.st_ino) == walked {
        Ok(())
    } else {
        Err(OsRefusal::forbidden(
            "the folder changed between the walk and the open",
        ))
    }
}

/// One file by descriptor: opened from the folder with `O_NOFOLLOW` (and `O_NONBLOCK`, so a pipe never blocks the read), every fact from the
/// descriptor.
fn read_one(folder: &OwnedFd, name: &str, limits: Limits) -> Result<String, Ignored> {
    use std::os::unix::fs::MetadataExt as _;
    let fd = rustix::fs::openat(
        folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| {
        if e == rustix::io::Errno::LOOP {
            Ignored::Link
        } else {
            Ignored::Unreadable
        }
    })?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| Ignored::Unreadable)?;
    if !meta.is_file() {
        return Err(Ignored::NotARegularFile);
    }
    if meta.uid() != limits.owner {
        return Err(Ignored::WrongOwner);
    }
    if meta.mode() & 0o022 != 0 {
        return Err(Ignored::WritableByOthers);
    }
    if meta.len() > limits.max_file_bytes {
        return Err(Ignored::TooBig);
    }
    // The size can grow after the look: the read itself is bounded too.
    let mut bytes = Vec::new();
    file.take(limits.max_file_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Ignored::Unreadable)?;
    if bytes.len() as u64 > limits.max_file_bytes {
        return Err(Ignored::TooBig);
    }
    String::from_utf8(bytes).map_err(|_| Ignored::Unreadable)
}

fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
}

fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn words(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split(is_gap)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
}

/// The text of one file: sections `[id]` and `key=value` lines; a line that starts with white space continues the value above it (dnf's
/// lists). Nothing is evaluated.
fn parse(file: &str, text: &str, found: &mut DnfSources) {
    let mut current: Option<(DnfRepo, Option<(String, String)>)> = None;
    let mut skipping = false;
    let flush = |current: &mut Option<(DnfRepo, Option<(String, String)>)>,
                 found: &mut DnfSources| {
        if let Some((mut repo, last)) = current.take() {
            if let Some((key, value)) = last {
                apply(&mut repo, &key, &value);
            }
            if found.repos.iter().any(|r| r.id == repo.id) {
                found.notices.push(Notice {
                    file: file.to_owned(),
                    why: Ignored::DuplicateSection,
                });
            } else {
                found.repos.push(repo);
            }
        }
    };
    for raw in text.lines() {
        if raw.chars().any(|c| c.is_control() && c != '\t') {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            flush(&mut current, found);
            if is_plain_id(inner) {
                skipping = false;
                current = Some((
                    DnfRepo {
                        file: file.to_owned(),
                        id: inner.to_owned(),
                        enabled: true,
                        ..DnfRepo::default()
                    },
                    None,
                ));
            } else {
                skipping = true;
                found.notices.push(Notice {
                    file: file.to_owned(),
                    why: Ignored::BadSectionName,
                });
            }
            continue;
        }
        if skipping {
            continue;
        }
        let Some((repo, last)) = current.as_mut() else {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        };
        if raw.starts_with([' ', '\t']) {
            // a continuation of the value above
            if let Some((_, value)) = last.as_mut() {
                value.push(' ');
                value.push_str(line);
                continue;
            }
        }
        let Some((key, value)) = line.split_once('=') else {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        };
        if let Some((k, v)) = last.take() {
            apply(repo, &k, &v);
        }
        *last = Some((key.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    flush(&mut current, found);
}

fn apply(repo: &mut DnfRepo, key: &str, value: &str) {
    match key {
        "name" => repo.name = Some(value.to_owned()),
        "baseurl" | "metalink" | "mirrorlist" => {
            let kind = match key {
                "baseurl" => UrlKind::Base,
                "metalink" => UrlKind::Metalink,
                _ => UrlKind::Mirrorlist,
            };
            if url_value_is_unsafe(value) {
                // Fail closed (A3 M2, A4 K7): a `,` is legal in userinfo, so a password can be cut into two words; nothing of the value
                // is held, only that it carried a credential.
                repo.has_credentials = true;
                repo.urls.push(SourceUrl {
                    kind,
                    text: "[redacted]".to_owned(),
                });
            } else {
                repo.urls
                    .extend(words(value).map(|text| SourceUrl { kind, text }));
            }
        }
        "enabled" => repo.enabled = flag(value).unwrap_or(false),
        "gpgcheck" => repo.signature_check = Some(flag(value).unwrap_or(false)),
        "repo_gpgcheck" => repo.metadata_signature_check = Some(flag(value).unwrap_or(false)),
        "gpgkey" => repo.keys.extend(words(value)),
        _ if SECRET_KEYS.contains(&key) => repo.has_credentials = true,
        _ => {
            // Any other key may carry a `scheme://user:pass@host` value (`proxy=`): it is held redacted and the repo is marked (A4 M2).
            let mut clean = redacted_words(value);
            // Fail closed (K5 of A4): a `,` is legal in userinfo, so a url can be split inside its password; when a `://` value still has an
            // `@` after the redaction nothing of it is held.
            if (clean.contains("://") && clean.contains('@')) || has_schemeless_userinfo(&clean) {
                "[redacted]".clone_into(&mut clean);
            }
            if clean != value {
                repo.has_credentials = true;
            }
            repo.other.push((key.to_owned(), clean));
        }
    }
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

/// A word with `user:pass@` and no scheme (`proxy=u:p@host:3128`): the part before the `@` has a `:` and no `/`.
fn has_schemeless_userinfo(value: &str) -> bool {
    value.split(is_gap).any(|word| {
        !word.contains("://")
            && word
                .split_once('@')
                .is_some_and(|(before, _)| before.contains(':') && !before.contains('/'))
    })
}

/// A url value that cannot be cut cleanly: after the per-word redaction an `@` is left, or a word with an `@` has no scheme.
fn url_value_is_unsafe(value: &str) -> bool {
    value.contains('@')
        && (redacted_words(value).contains('@')
            || value
                .split(is_gap)
                .any(|word| word.contains('@') && !word.contains("://")))
}

/// White space and a comma separate the words of a value (the same as `words`).
fn is_gap(c: char) -> bool {
    c.is_whitespace() || c == ','
}

/// A value with every word that has a `user:pass@` in its authority redacted; a value without one is returned as it was.
fn redacted_words(value: &str) -> String {
    if !value.contains('@') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while !rest.is_empty() {
        let end = rest.find(is_gap).unwrap_or(rest.len());
        out.push_str(&redacted(&rest[..end]));
        let gap = rest[end..]
            .find(|c: char| !is_gap(c))
            .map_or(rest.len(), |at| end + at);
        out.push_str(&rest[end..gap]);
        rest = &rest[gap..];
    }
    out
}

/// `scheme://user:pass@host/...` -> `scheme://host/...` for any text with a `://` followed by an `@` before the first `/`.
fn redacted(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority_end = rest.find('/').unwrap_or(rest.len());
        if let Some(at) = rest[..authority_end].rfind('@') {
            return format!("{scheme}://{}", &rest[at + 1..]);
        }
    }
    url.to_owned()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_in_a_url_is_never_in_the_debug_text() {
        let repo = DnfRepo {
            urls: [
                "https://anna:secret@mirror.example/os?x=1",
                "https://plain.example/os",
                "file:///srv/local",
            ]
            .into_iter()
            .map(|text| SourceUrl {
                kind: UrlKind::Base,
                text: text.to_owned(),
            })
            .collect(),
            ..DnfRepo::default()
        };
        let text = format!("{repo:?}");
        assert!(!text.contains("secret") && !text.contains("anna"), "{text}");
        assert!(text.contains("https://mirror.example/os?x=1"), "{text}");
        assert!(text.contains("https://plain.example/os"), "{text}");
        assert_eq!(
            repo.urls[0].text, "https://anna:secret@mirror.example/os?x=1",
            "the fact itself is kept"
        );
    }

    #[test]
    fn a_credential_key_is_a_fact_and_its_value_is_never_held() {
        let mut found = DnfSources::default();
        parse(
            "a.repo",
            "[r]\nbaseurl=https://x.example/\nusername=anna\npassword=hunter2\nproxy_password=p\nfoo=bar\n",
            &mut found,
        );
        let repo = &found.repos[0];
        assert!(repo.has_credentials);
        assert_eq!(repo.other, [("foo".to_owned(), "bar".to_owned())]);
        let text = format!("{repo:?}");
        assert!(
            !text.contains("hunter2") && !text.contains("anna"),
            "{text}"
        );
    }

    #[test]
    fn a_credential_in_any_other_value_is_held_redacted_and_marks_the_repo() {
        let mut found = DnfSources::default();
        parse(
            "a.repo",
            "[r]\nbaseurl=https://x.example/\nproxy=http://anna:hunter2@proxy.example:3128\nfoo=a@b.example\n",
            &mut found,
        );
        let repo = &found.repos[0];
        assert!(repo.has_credentials);
        assert_eq!(
            repo.other,
            [
                ("proxy".to_owned(), "http://proxy.example:3128".to_owned()),
                ("foo".to_owned(), "a@b.example".to_owned())
            ]
        );
        let text = format!("{repo:?}");
        assert!(
            !text.contains("hunter2") && !text.contains("anna"),
            "{text}"
        );
    }

    #[test]
    fn a_password_with_a_comma_fails_closed() {
        let mut found = DnfSources::default();
        parse(
            "a.repo",
            "[r]\nbaseurl=https://x.example/\nproxy=http://u:pa,ss@host:3128\n",
            &mut found,
        );
        let repo = &found.repos[0];
        assert!(repo.has_credentials);
        assert_eq!(repo.other, [("proxy".to_owned(), "[redacted]".to_owned())]);
        assert!(!format!("{repo:?}").contains("pa,ss"));
    }

    #[test]
    fn a_url_with_a_comma_in_the_password_is_held_whole_as_redacted() {
        let mut found = DnfSources::default();
        parse(
            "a.repo",
            "[r]\nbaseurl=http://u:pa,ss@host/\nmetalink=https://ok.example/m\nproxy=u:p@host:3128\n",
            &mut found,
        );
        let repo = &found.repos[0];
        assert!(repo.has_credentials);
        assert_eq!(repo.urls[0].text, "[redacted]");
        assert_eq!(repo.urls[1].text, "https://ok.example/m");
        assert_eq!(repo.other, [("proxy".to_owned(), "[redacted]".to_owned())]);
        let seen = format!("{repo:?} {}", repo.change_key());
        assert!(
            !seen.contains("pa,ss") && !seen.contains("u:p") && !seen.contains("ss@"),
            "{seen}"
        );
    }

    #[test]
    fn a_comma_list_of_urls_is_redacted_word_by_word() {
        assert_eq!(
            redacted_words("http://a:p@x.example/a,http://b:q@y.example/b c"),
            "http://x.example/a,http://y.example/b c"
        );
    }

    #[test]
    fn the_folder_that_was_opened_must_be_the_folder_that_was_walked() {
        let folder = rustix::fs::open(
            "/usr/bin",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .expect("a folder");
        let meta = rustix::fs::fstat(&folder).expect("facts");
        let own = (meta.st_dev, meta.st_ino);
        assert!(same_folder(own, &folder).is_ok());
        assert!(
            same_folder((own.0, own.1 + 1), &folder).is_err(),
            "a swapped folder"
        );
    }
}
