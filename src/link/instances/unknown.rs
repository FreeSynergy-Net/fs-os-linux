//! An instance a system cannot prove: it is never ended.
//!
//! Pattern: Null Object (for the end) - without a handle there is no proof, so every end is `Unknown` (ask the person).

use fs_kernel_os::link::{EndRefused, ExpectedProgram, Instance};

/// A process named by a number the system gives no handle for.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) struct UnknownInstance(u32);

impl UnknownInstance {
    /// The instance of the process `pid`.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub(crate) const fn of(pid: u32) -> Self {
        Self(pid)
    }
}

impl Instance for UnknownInstance {
    fn number_for_report(&self) -> Option<u32> {
        Some(self.0)
    }

    fn end(&self, _expected: &ExpectedProgram) -> Result<(), EndRefused> {
        Err(EndRefused::Unknown)
    }
}
