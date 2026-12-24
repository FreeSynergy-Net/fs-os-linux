//! An instance on Linux: a pidfd.
//!
//! Pattern: Proxy (the pidfd is the process) + Template method (`end`: prove through the handle, then signal through the handle).

use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use fs_kernel_os::link::{EndRefused, ExpectedProgram, Instance};
use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::process::{Pid, PidfdFlags, Signal};

/// A process of this system, held by a pidfd and named by the number only for the files of `/proc` that tell about it.
pub(crate) struct PidfdInstance {
    pid: u32,
    handle: OwnedFd,
}

impl PidfdInstance {
    /// Holds the process `pid` (the number the kernel named for the connection) by a pidfd.
    ///
    /// # Errors
    /// The process is gone already (`NotFound`), or the system refuses.
    pub(crate) fn open(pid: u32) -> io::Result<Self> {
        let number = i32::try_from(pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a process"))?;
        let handle = rustix::process::pidfd_open(number, PidfdFlags::empty())?;
        Ok(Self { pid, handle })
    }

    /// The handle `handle` for the number `pid` (the tests pair them by hand; the way never does).
    #[cfg(test)]
    pub(crate) const fn from_parts(pid: u32, handle: OwnedFd) -> Self {
        Self { pid, handle }
    }

    /// The handle alone (the tests pair it with another number).
    #[cfg(test)]
    pub(crate) fn into_handle(self) -> OwnedFd {
        self.handle
    }

    /// Whether the process behind the handle has not ended: the pidfd turns readable when it ends.
    fn alive(&self) -> io::Result<bool> {
        let mut fds = [PollFd::new(&self.handle, PollFlags::IN)];
        let none = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        Ok(rustix::event::poll(&mut fds, Some(&none))? == 0)
    }

    /// The program file of the process, as the system names it (`/proc/<pid>/exe`); `None` where the process is gone.
    fn program_file(&self) -> io::Result<Option<PathBuf>> {
        match std::fs::read_link(format!("/proc/{}/exe", self.pid)) {
            Ok(path) => Ok(Some(path)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn system(e: io::Error) -> EndRefused {
    EndRefused::System(e)
}

impl Instance for PidfdInstance {
    fn number_for_report(&self) -> Option<u32> {
        Some(self.pid)
    }

    fn end(&self, expected: &ExpectedProgram) -> Result<(), EndRefused> {
        // Never this process (a server of the same process has our own number), never init or a process group.
        if self.pid <= 1 || i32::try_from(self.pid) == Ok(rustix::process::getpid().as_raw_pid()) {
            return Err(EndRefused::ThisProcess);
        }
        // Every file below is read while the pidfd is held, and the process is looked at again AFTER the reads: a process that
        // lives still has its number, so the files were its own.
        let owner = match std::fs::metadata(format!("/proc/{}", self.pid)) {
            Ok(meta) => meta.uid(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(system(e)),
        };
        if owner != rustix::process::geteuid().as_raw() {
            return Err(EndRefused::OtherUser);
        }
        if let ExpectedProgram::ProgramFile(wanted) = expected {
            match self.program_file().map_err(system)? {
                None => return Ok(()),
                Some(found) if !same_file(&found, wanted) => return Err(EndRefused::OtherProgram),
                Some(_) => {}
            }
        }
        if !self.alive().map_err(system)? {
            return Ok(()); // ended while we looked: that is what was wanted
        }
        match rustix::process::pidfd_send_signal(&self.handle, Signal::TERM) {
            // The process ended between the proof and the signal.
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(e) => Err(system(e.into())),
        }
    }
}

/// Whether two program files are the same file (the path as given, or the same file after resolving links).
fn same_file(found: &std::path::Path, wanted: &std::path::Path) -> bool {
    found == wanted
        || matches!((found.canonicalize(), wanted.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
