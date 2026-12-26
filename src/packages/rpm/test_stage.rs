//! Pattern: Test Double - checked bytes for the tests: the proof is made by a verifier that always vouches, for exactly these bytes.
use std::path::Path;

use fs_kernel_registry::Keyed;
use fs_kernel_signing::{
    Digest, Fingerprint, Purpose, Staged, Verified, Verifier, VerifyError, VerifyRequest,
};
use fs_kernel_types::contract_name::CheckedName;
use fs_module_packages_system::{Order, PackageName, Version};

struct Signer;

#[allow(clippy::unnecessary_literal_bound)] // the signature of the trait is fixed
impl Keyed for Signer {
    fn key(&self) -> &str {
        "test"
    }
}

impl Verifier for Signer {
    fn verify(&self, request: &VerifyRequest<'_>) -> Result<Verified, VerifyError> {
        Verified::by(self, request.purpose, request.digest.clone(), fingerprint())
            .ok_or(VerifyError::Missing)
    }
}

pub(crate) fn fingerprint() -> Fingerprint {
    Fingerprint::parse(&"0".repeat(40)).expect("a fingerprint")
}

/// The proof for the bytes with `digest`.
pub(crate) fn proof(digest: &Digest) -> Verified {
    let purpose = Purpose::parse("package").expect("a purpose");
    Signer
        .verify(&VerifyRequest::new(Path::new("test"), digest, &purpose))
        .expect("the test signer vouches")
}

/// The bytes of a pretended package are `name|version`; the proof is for exactly these bytes.
pub(crate) fn staged(text: &str) -> Staged {
    let proof = proof(&Digest::of(text.as_bytes()));
    Staged::new(proof, text.as_bytes().to_vec()).expect("the hash of these bytes")
}

/// The order for `name` at 1.0.0 over `staged`.
pub(crate) fn order<'a>(name: &'a PackageName, staged: &'a Staged) -> Order<'a> {
    Order::new(name, Version::new(1, 0, 0), staged, "")
}
