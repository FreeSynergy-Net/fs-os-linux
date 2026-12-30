//! The loader of the signed plan: reads the plan file and its detached signature of a person, then lets a [`Verify`] (the door's verifier)
//! judge the BYTES. Nothing is parsed here: a plan is parsed only after the signature held, by [`run_plan`](super::run_plan).
//!
//! Pattern: Adapter (the folder of the person on one side, the door's verifier port on the other) + Chain of checks (the person's way).

use std::ffi::OsString;
use std::path::PathBuf;

use fs_core_os::PlanId;

use super::person::{open_person_folder, passwd_home, read_person_file};
use super::{LoadedPlan, PlanLoader, Reason};

/// The most bytes of a plan file or of its signature.
pub const MAX_PLAN_FILE: u64 = 64 * 1024;

/// Judges the signed bytes of a plan: the signature against the pinned keys, and that the digest of the bytes is the asked id. The door's
/// `KeyPlanVerifier` is the production implementation; it answers the exact bytes it hashed.
pub trait Verify {
    /// The verified bytes of the plan `id`.
    ///
    /// # Errors
    /// Any reason; the helper refuses with the one equal answer.
    fn verify(&self, id: &PlanId, plan: &[u8], signature: &[u8]) -> Result<Vec<u8>, Reason>;
}

/// Reads `<runtime>/<uid>/fs-install/<plan id>.plan` and `.sig`: the runtime folder of the person must be theirs and private, below it the
/// folder `fs-install`, never a link.
#[derive(Debug)]
pub struct FolderPlanLoader<V: Verify> {
    runtime: PathBuf,
    passwd: PathBuf,
    verifier: V,
}

impl<V: Verify> FolderPlanLoader<V> {
    /// A loader over the runtime root (`/run/user` in production), the passwd file (`/etc/passwd`) and the verifier.
    #[must_use]
    pub const fn new(runtime: PathBuf, passwd: PathBuf, verifier: V) -> Self {
        Self {
            runtime,
            passwd,
            verifier,
        }
    }

    /// The home of the person from the passwd file (the staged files live below it).
    ///
    /// # Errors
    /// See [`passwd_home`].
    pub fn home_of(&self, uid: u32) -> Result<PathBuf, Reason> {
        passwd_home(&self.passwd, uid)
    }
}

impl<V: Verify> PlanLoader for FolderPlanLoader<V> {
    fn load(&self, id: &PlanId, person: u32) -> Result<LoadedPlan, Reason> {
        let uid = person.to_string();
        let folder = open_person_folder(&self.runtime, &[uid.as_str(), "fs-install"], person)?;
        let name = id.to_hex();
        let plan = read_person_file(
            &folder,
            &OsString::from(format!("{name}.plan")),
            person,
            MAX_PLAN_FILE,
        )?;
        let signature = read_person_file(
            &folder,
            &OsString::from(format!("{name}.sig")),
            person,
            MAX_PLAN_FILE,
        )?;
        let bytes = self.verifier.verify(id, &plan, &signature)?;
        Ok(LoadedPlan { bytes })
    }

    fn consume(&self, id: &PlanId, person: u32) {
        let uid = person.to_string();
        let Ok(folder) = open_person_folder(&self.runtime, &[uid.as_str(), "fs-install"], person)
        else {
            return;
        };
        let name = id.to_hex();
        for suffix in ["plan", "sig"] {
            let _ = rustix::fs::unlinkat(
                &folder,
                format!("{name}.{suffix}"),
                rustix::fs::AtFlags::empty(),
            );
        }
    }
}
