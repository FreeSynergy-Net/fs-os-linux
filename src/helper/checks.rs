//! The checks of a plan that need no file: the id, the boot and the time.
//!
//! Pattern: Specification (the checks of a plan that need no file).

use fs_core_os::{InstallPlan, PlanId};
use fs_core_time::{BootId, Ticks};

use super::Reason;

/// `bytes` are the verified bytes of the plan that was asked for as `asked`; `plan` was parsed from them; `boot` and `now` are the boot id and the
/// boot-clock ticks of THIS machine read once.
///
/// # Errors
/// `IdDiffers` (the bytes are not the asked plan), `OtherBoot`, `Expired` (the plan holds until `expires`, not at it).
pub fn check_plan(
    plan: &InstallPlan,
    bytes: &[u8],
    asked: &PlanId,
    boot: &BootId,
    now: Ticks,
) -> Result<(), Reason> {
    if PlanId::of_plan(bytes) != *asked {
        return Err(Reason::IdDiffers);
    }
    if plan.boot() != boot {
        return Err(Reason::OtherBoot);
    }
    if now >= plan.expires() {
        return Err(Reason::Expired);
    }
    Ok(())
}
