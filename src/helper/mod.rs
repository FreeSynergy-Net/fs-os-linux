//! The install helper: the ONE root-side code of an elevation. The person's UI signs a plan; polkit authenticates; the helper is started
//! with the 64 hex digits of the plan id and nothing else. Everything the helper does is a small function here that takes its places as
//! arguments, so every row runs as a plain person with folders the test owns; the production values (root as the owner, the folders below
//! `/var/lib`) are the constants of the binary.
//!
//! Pattern: Specification (the checks of a plan) + Template Method (the order of a run: check the plan, claim the nonce, copy the staged file,
//! build the command). Nothing here asks a question on a terminal: the consent is the signature over the plan bytes (the plan verifier of the
//! door), checked before these functions are called.
//!
//! The outward answer of every refusal is ONE equal [`Refused`]; the reason ([`Reason`]) is for the helper's own log only.

mod argv;
mod checks;
mod copy;
mod entry;
mod installed;
mod installs;
mod ledger;
mod loader;
mod person;
mod reason;
mod rpm_header;
mod run;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_entry;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_person;
#[cfg(test)]
mod tests_rpm_header;
#[cfg(test)]
mod tests_run;
#[cfg(test)]
mod tests_tool;
mod tool_proof;

pub use argv::{DNF5, RPM, command_for, installs_command};
pub use checks::check_plan;
pub use copy::{StagedCopy, copy_staged};
pub use entry::{LoadedPlan, PlanLoader, enter, person_from_env, plan_id_from_args};
pub use installed::Installed;
pub use ledger::{Ledger, MAX_LEDGER_ENTRIES};
pub use loader::{FolderPlanLoader, MAX_PLAN_FILE, Verify};
pub use person::{open_person_folder, passwd_home, read_person_file};
pub use rpm_header::{
    HeaderError, MAX_INDEX_ENTRIES, MAX_STORE_BYTES, RpmIdentity, identity_of_file, read_identity,
};
pub use run::{Places, ProcessRunner, Runner, run_plan};
pub use tool_proof::{ProvenRunner, prove_root_tool};

pub use reason::{Reason, Refused};
