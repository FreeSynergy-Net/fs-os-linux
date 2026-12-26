//! Pattern: Test Double - the bench of the tests of the kind `tar-gz`: the kind behind the rules of `fs_module_packages_system::Native`, driven with
//! orders over bytes whose proof a signer that always vouches made (the command door is the module's, with its own tests).

use std::fs;
use std::path::{Path, PathBuf};

use fs_kernel_registry::Keyed;
use fs_kernel_signing::{
    Digest, Fingerprint, Purpose, Staged, Verified, Verifier, VerifyError, VerifyRequest,
};
use fs_kernel_types::contract_name::CheckedName;
use fs_module_packages_system::{
    ElevatedRun, Ended, Finished, Native, Order, OsRefusal, PackageName, Presence, Privilege,
    Version,
};

use super::{RunningCheck, TarGz};

/// The signer of the tests: it vouches for every digest.
struct Signer;

#[allow(clippy::unnecessary_literal_bound)] // the signature of the trait is fixed
impl Keyed for Signer {
    fn key(&self) -> &str {
        "conformance"
    }
}

impl Verifier for Signer {
    fn verify(&self, request: &VerifyRequest<'_>) -> Result<Verified, VerifyError> {
        Verified::by(self, request.purpose, request.digest.clone(), fingerprint())
            .ok_or(VerifyError::Missing)
    }
}

/// The host's privilege: the person always agrees (a tar.gz never uses it).
pub(crate) struct Agrees;

impl Privilege for Agrees {
    fn ask(&self, _run: &ElevatedRun) -> Result<Finished, OsRefusal> {
        Ok(Finished::silent(Ended::Succeeded))
    }
}

/// The fingerprint of every proof the test signer hands out.
pub(crate) fn fingerprint() -> Fingerprint {
    Fingerprint::parse(&"0".repeat(40)).expect("a fingerprint")
}

/// The proof of the test signer for `bytes`.
fn proof(bytes: &[u8]) -> Verified {
    let purpose = Purpose::parse("package").expect("a purpose");
    Signer
        .verify(&VerifyRequest::new(
            Path::new("test"),
            &Digest::of(bytes),
            &purpose,
        ))
        .expect("the test signer vouches")
}

/// A stage entry for exactly these bytes.
pub(crate) fn staged(bytes: &[u8]) -> Staged {
    Staged::new(proof(bytes), bytes.to_vec()).expect("the hash of these bytes")
}

/// A checked package name.
pub(crate) fn name(text: &str) -> PackageName {
    PackageName::new(text).expect("a name")
}

/// A program that is never running.
pub(crate) struct Idle;

impl RunningCheck for Idle {
    fn is_running(&self, _: &str) -> bool {
        false
    }
}

/// A program that is always running.
pub(crate) struct Busy;

impl RunningCheck for Busy {
    fn is_running(&self, _: &str) -> bool {
        true
    }
}

/// The kind of the tree under `root` behind the rules of `Native`.
pub(crate) fn tar_gz(root: &Path) -> Native<TarGz> {
    Native::new(TarGz::new(root, Box::new(Idle)))
}

/// Installs or updates `package` at `version` from `bytes` the way the module does: one order, the rules of `Native`. The error is the
/// detail of the refusal.
pub(crate) fn put(
    root: &Path,
    package: &str,
    version: Version,
    bytes: &[u8],
) -> Result<(), String> {
    let stage = staged(bytes);
    let package = name(package);
    tar_gz(root)
        .place(&Order::new(&package, version, &stage, "test"), &Agrees)
        .map_err(|refusal| refusal.detail().to_owned())
}

/// The way back the person chooses: to a kept version (`Some`), or taking a fresh install away (`None`).
pub(crate) fn restore(root: &Path, package: &str, previous: Option<Version>) -> Result<(), String> {
    let object = tar_gz(root);
    let Some(package) = PackageName::new(package) else {
        return Err("bad-name".into());
    };
    match previous {
        Some(version) => object.downgrade(&package, &version, &Agrees),
        None => object.go_back(&package, &Presence::Absent, &Agrees),
    }
    .map_err(|refusal| refusal.detail().to_owned())
}

/// The bytes of a `.tar.gz` that holds the entries `(path, kind, link, content)`, each with the mode `0o755`.
pub(crate) fn raw_tar(entries: &[(&str, tar::EntryType, &str, &[u8])]) -> Vec<u8> {
    let mut raw = Vec::new();
    let encoder = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (path, kind, link, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(*kind);
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        if !link.is_empty() {
            header.set_link_name(link).expect("a link name");
        }
        header.set_cksum();
        builder
            .append_data(&mut header, path, *data)
            .expect("an entry");
    }
    builder
        .into_inner()
        .expect("the encoder")
        .finish()
        .expect("the stream");
    raw
}

/// The bytes of an archive with one runnable file `bin/prog` that holds `content`.
pub(crate) fn bytes(content: &str) -> Vec<u8> {
    raw_tar(&[("bin/prog", tar::EntryType::Regular, "", content.as_bytes())])
}

/// What the `current` link of `tasks` shows of `bin/prog`.
pub(crate) fn active(root: &Path) -> String {
    fs::read_to_string(root.join("current/tasks/bin/prog")).expect("the active file")
}

/// The sorted names inside `directory`.
pub(crate) fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(directory)
        .expect("a folder")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

/// A root below `base` that does not exist yet.
pub(crate) fn root_in(base: &Path) -> PathBuf {
    base.join("root")
}
