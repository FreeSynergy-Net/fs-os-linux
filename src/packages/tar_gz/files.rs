//! Pattern: Facade over the list of files of the manifest store (`ManifestStore`): collect the files of a tree with their checksums and
//! write the list at install ([`record_install`]). The list is the truth for "what we installed"; the check against it is `verify.rs`.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::manifest::{FileRecord, Manifest, ManifestStore};

/// The version of the schema of a list.
const SCHEMA: u32 = 1;

/// The bytes as lower-case hexadecimal text.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The checksum of a file, written `sha256:<hex>`.
pub(crate) fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut sum = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        sum.update(&buffer[..count]);
    }
    Ok(format!("sha256:{}", hex(&sum.finalize())))
}

/// The permission bits of a file (0 where the system has none).
#[cfg(unix)]
pub(crate) fn mode_of(meta: &fs::Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o7777
}

/// The permission bits of a file (0 where the system has none).
#[cfg(not(unix))]
pub(crate) fn mode_of(_meta: &fs::Metadata) -> u32 {
    0
}

/// The path of `path` below `base`, written with `/` on every system.
pub(crate) fn relative_text(base: &Path, path: &Path) -> io::Result<String> {
    Ok(path
        .strip_prefix(base)
        .map_err(io::Error::other)?
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

/// Walks `directory` and adds every regular file to `out`.
fn walk(base: &Path, directory: &Path, out: &mut Vec<FileRecord>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            walk(base, &path, out)?;
        } else if meta.is_file() {
            out.push(FileRecord {
                path: relative_text(base, &path)?,
                hash: hash_file(&path)?,
                size: meta.len(),
                mode: mode_of(&meta),
            });
        }
    }
    Ok(())
}

/// Every regular file below `directory` with its checksum, sorted by path. Links and special files are not part of a package.
///
/// # Errors
/// `io::Error` when a file cannot be read.
pub fn collect(directory: &Path) -> io::Result<Vec<FileRecord>> {
    let mut out = Vec::new();
    walk(directory, directory, &mut out)?;
    out.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(out)
}

/// The folder of one version of a package.
pub(crate) fn package_dir(root: &Path, name: &str, version: &str) -> PathBuf {
    root.join("packages").join(name).join(version)
}

/// Writes the list of the files the install just unpacked for `name` `version`.
///
/// # Errors
/// A sentence when the unpacked folder is not there, a file cannot be read or the list cannot be written.
pub fn record_install(
    root: &Path,
    name: &str,
    version: &str,
    source: &str,
    signer: &str,
) -> Result<(), String> {
    let files = collect(&package_dir(root, name, version))
        .map_err(|error| format!("{name}: files not listed: {error}"))?;
    let recorded_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let manifest = Manifest {
        schema: SCHEMA,
        name: name.to_owned(),
        version: version.to_owned(),
        source: source.to_owned(),
        signer: signer.to_owned(),
        recorded_at,
        files,
    };
    ManifestStore::new(root)
        .save(&manifest)
        .map_err(|error| format!("{name}: the list of files was not saved: {error:?}"))
}

/// Whether a path of a record is relative and plain: written with `/`, every part a normal name (no empty part, no `.`, no `..`, no
/// root or drive, no control character). One function for every place that reads a path from a list.
pub(crate) fn plain_relative(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.chars().any(char::is_control)
        && rel.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && Path::new(rel)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// The path of a record below `dir`: `Path::join` never replaces the base because `rel` is plain, and the result stays below `dir`.
/// `None` for anything else. The ONE place where a path read from a list becomes a path on the disk.
pub(crate) fn within(dir: &Path, rel: &str) -> Option<PathBuf> {
    let path = dir.join(rel);
    (plain_relative(rel) && path.starts_with(dir)).then_some(path)
}
