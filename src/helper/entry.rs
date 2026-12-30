//! The entry of the helper program: what the process is given (one plan id as its only argument, the person from the elevation prompt) and
//! the one answer it gives back. The plan itself is loaded through a [`PlanLoader`]: where the signed plan lives and how its signature is
//! checked is the loader's business (the door's verifier plugs in there); everything after that is [`run_plan`](super::run_plan).
//!
//! Pattern: Facade (one function for the whole run) + Adapter port ([`PlanLoader`]). Every refusal is the ONE equal [`Refused`](super::Refused);
//! the reason goes to the log of the caller.

use std::ffi::{OsStr, OsString};

use fs_core_os::PlanId;
use fs_core_time::{BootId, Ticks};

use super::{Places, Reason, Runner, run_plan};

/// The signed plan, already verified by the loader: the exact bytes that were signed.
#[derive(Debug)]
pub struct LoadedPlan {
    /// The verified bytes (the id is `PlanId::of_plan` over them; the entry checks it again).
    pub bytes: Vec<u8>,
}

/// Loads the verified plan for an id. The implementation finds the signed file, checks its signature against the pinned keys (the door's
/// `KeyPlanVerifier`) and answers the exact bytes; it never answers bytes of another plan.
pub trait PlanLoader {
    /// The verified plan of `id`.
    ///
    /// # Errors
    /// Any `Reason` (usually `IdDiffers` or `Io`); the entry gives the same answer outward for all of them.
    fn load(&self, id: &PlanId, person: u32) -> Result<LoadedPlan, Reason>;

    /// The plan is consumed (the run ended well or was refused): the files it was read from go. Best effort; the default removes nothing.
    fn consume(&self, _id: &PlanId, _person: u32) {}
}

/// The plan id the process was started with: exactly ONE argument after the program name, exactly 64 lower-case hex digits.
///
/// # Errors
/// `BadPlan` for no argument, more than one, or an argument that is not a plan id (an option, a path, upper case, a wrong length).
pub fn plan_id_from_args(args: &[OsString]) -> Result<PlanId, Reason> {
    match args {
        [_program, one] => one
            .to_str()
            .and_then(PlanId::from_hex)
            .ok_or(Reason::BadPlan),
        _ => Err(Reason::BadPlan),
    }
}

/// The person who asked, from the `PKEXEC_UID` that polkit sets for the program it starts: decimal digits only, and never root (a plan for
/// root's own session is not an elevation).
///
/// # Errors
/// `BadPlan` when the value is missing, is not plain decimal digits, does not fit a user id, or is 0.
pub fn person_from_env(value: Option<&OsStr>) -> Result<u32, Reason> {
    let text = value.and_then(OsStr::to_str).ok_or(Reason::BadPlan)?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Reason::BadPlan);
    }
    match text.parse::<u32>() {
        Ok(0) | Err(_) => Err(Reason::BadPlan),
        Ok(uid) => Ok(uid),
    }
}

/// One whole run: the id from the arguments, the person from the environment value, the verified plan from the loader, then
/// [`run_plan`](super::run_plan). `places.person` is set from `person_value` (a caller cannot name another person than the prompt's).
///
/// # Errors
/// A [`Reason`] for the log; the process answers outward with the one equal refusal and a failure exit code.
pub fn enter(
    args: &[OsString],
    person_value: Option<&OsStr>,
    loader: &dyn PlanLoader,
    boot: &BootId,
    now: Ticks,
    places: &Places,
    runner: &dyn Runner,
) -> Result<(), Reason> {
    let id = plan_id_from_args(args)?;
    let person = person_from_env(person_value)?;
    let verified = loader.load(&id, person)?;
    let places = Places {
        person,
        ..places.clone()
    };
    let outcome = run_plan(&verified.bytes, &id, boot, now, &places, runner);
    loader.consume(&id, person);
    outcome
}
