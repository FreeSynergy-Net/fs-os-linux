//! The boot id and the boot-time counter the proof's expiry is read against.
//!
//! Pattern: Strategy - the same reading as the family's boot clock: the boot id, the ticks from `CLOCK_BOOTTIME`, the boot id again, and
//! `None` when the two ids differ (a reboot between the looks). Never wall time, never `Instant`.
//! Card: take the reading from `fs-os-unix-peer::BootClock` once that crate is indexed, and delete this file.

use fs_core_time::{BootId, Ticks};

/// The boot id and ticks of one consistent look, or `None`.
pub(crate) fn now() -> Option<(BootId, Ticks)> {
    let before = boot_id()?;
    let at = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
    let secs = u64::try_from(at.tv_sec).ok()?;
    let nanos = u32::try_from(at.tv_nsec).ok()?;
    let ticks = Ticks::since_boot(std::time::Duration::new(secs, nanos));
    let after = boot_id()?;
    (before == after).then_some((before, ticks))
}

fn boot_id() -> Option<BootId> {
    let text = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    BootId::parse(text.trim()).ok()
}
