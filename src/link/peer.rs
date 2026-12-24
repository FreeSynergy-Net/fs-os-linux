//! The peer of a connection, held and proved to be the declared binary of an installed package (kernel (f)3, rows of Advisor3 + 4).
//!
//! Pattern: Proxy (the pidfd IS the process: a reused number can never stand in) + Specification (the proof reads the executable of the
//! process through the kernel, never a path from the peer or its argv). Fail closed: no pidfd, a younger process than the accept, an
//! unreadable or deleted executable, a different file, or a process that ended while it was looked at: no seat.
//!
//! HONEST LIMITS (cards): the number comes from `SO_PEERCRED`, so the hold starts at the accept, not at the connect (`SO_PEERPIDFD`,
//! Linux 6.5, closes that gap once rustix wraps it: a process that ended and whose number was reused between the connect and the accept
//! and that is older than the accept is not caught); a same-user ptrace/exec trick is not stopped by this: the seat narrows, it does not
//! prove. Card K11 (Advisor4): after the check the same user can `exec` another file into the held process or `ptrace` it; the proof
//! is of the moment it was made (and of the start time, re-read after the reads), never of the later life of the process.

use std::fs;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;

use fs_kernel_os::{DeclaredBinary, HeldPeer, OsRefusal};
use rustix::process::{Pid, PidfdFlags};
use rustix::time::ClockId;

/// A peer process held by its pidfd, taken at the accept.
pub struct PeerHold {
    pid: u32,
    pidfd: OwnedFd,
    start: u64,
}

/// The start time of process `pid` in clock ticks since the boot (field 22 of `/proc/<pid>/stat`, read after the last `)` of the name).
fn start_ticks(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    after.split_whitespace().nth(19)?.parse().ok()
}

/// Ticks since the boot now (`CLOCK_BOOTTIME`, the clock of the start time).
fn now_ticks() -> u64 {
    let now = rustix::time::clock_gettime(ClockId::Boottime);
    let per_second = rustix::param::clock_ticks_per_second();
    u64::try_from(now.tv_sec).unwrap_or(0) * per_second
        + u64::try_from(now.tv_nsec).unwrap_or(0) * per_second / 1_000_000_000
}

fn has_ended(fd: &OwnedFd) -> bool {
    use rustix::event::{PollFd, PollFlags, poll};
    let mut fds = [PollFd::new(fd, PollFlags::IN)];
    // A pidfd turns readable when its process has ended.
    poll(
        &mut fds,
        Some(&rustix::time::Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        }),
    )
    .is_ok_and(|ready| ready > 0)
}

impl HeldPeer for PeerHold {
    fn is_declared(&self, declared: &DeclaredBinary) -> Result<(), OsRefusal> {
        self.check_declared(declared)
    }
}

impl PeerHold {
    /// Holds the process `pid` (the number `SO_PEERCRED` named) by a pidfd, RIGHT AFTER the accept.
    ///
    /// # Errors
    /// No pidfd (the target has none), the process is not there, or it started AFTER the accept (a reused number): no seat.
    pub fn at_accept(pid: u32) -> Result<Self, OsRefusal> {
        let accepted = now_ticks();
        let number = i32::try_from(pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| OsRefusal::cannot_prove("not a process number"))?;
        let pidfd = rustix::process::pidfd_open(number, PidfdFlags::empty())
            .map_err(|_| OsRefusal::cannot_prove("the peer cannot be held by a handle"))?;
        let start = start_ticks(pid)
            .ok_or_else(|| OsRefusal::cannot_prove("the start of the peer cannot be read"))?;
        if start > accepted {
            return Err(OsRefusal::forbidden(
                "the peer started after the accept: not the process that connected",
            ));
        }
        // The same process behind the number and the handle: the start time read again after the handle was taken.
        if has_ended(&pidfd) || start_ticks(pid) != Some(start) {
            return Err(OsRefusal::forbidden(
                "the peer is gone or is another process now",
            ));
        }
        Ok(Self { pid, pidfd, start })
    }

    /// Whether the peer is the declared binary: its executable, looked at through the kernel, is the file that was proved (device and
    /// inode), not a deleted one, and the process is still the same one afterwards. Asked again before every privileged call.
    ///
    /// # Errors
    /// The executable cannot be read, is deleted, is another file, or the process ended or changed while it was looked at.
    fn check_declared(&self, declared: &DeclaredBinary) -> Result<(), OsRefusal> {
        let exe = PathBuf::from(format!("/proc/{}/exe", self.pid));
        let text = fs::read_link(&exe)
            .map_err(|_| OsRefusal::cannot_prove("the executable of the peer cannot be read"))?;
        if text.to_string_lossy().ends_with(" (deleted)") {
            return Err(OsRefusal::forbidden(
                "the executable of the peer was replaced or deleted",
            ));
        }
        let meta = fs::metadata(&exe).map_err(|_| {
            OsRefusal::cannot_prove("the executable of the peer cannot be looked at")
        })?;
        let same = declared.is_file(meta.dev(), meta.ino());
        // The process looked at is the process held: still there, same start time, after the reads.
        if has_ended(&self.pidfd) || start_ticks(self.pid) != Some(self.start) {
            return Err(OsRefusal::forbidden(
                "the peer ended or changed while it was looked at",
            ));
        }
        if same {
            Ok(())
        } else {
            Err(OsRefusal::forbidden(
                "the peer is not the declared binary of an installed package",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use fs_kernel_os::{
        Anchor, PersonAnchors, PlaceRefusal, Places, SessionPerson, SystemAnchors, declare_binary,
    };

    use fs_kernel_os::HeldPeer as _;

    use super::PeerHold;

    struct Usr(SystemAnchors);

    impl Places for Usr {
        fn system(&self) -> &SystemAnchors {
            &self.0
        }
        fn person(&self, _: &SessionPerson) -> Result<PersonAnchors, PlaceRefusal> {
            Err(PlaceRefusal::Unreadable)
        }
    }

    fn usr() -> Usr {
        let bin = || Anchor::new("/usr/bin").expect("absolute");
        Usr(SystemAnchors {
            starter: bin(),
            modules: bin(),
            programs: bin(),
            share: bin(),
            tools: vec![],
            elevatable: vec![],
        })
    }

    #[test]
    fn a_peer_is_the_declared_binary_only_when_its_executable_is_that_file() {
        let mut peer = Command::new("/usr/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .expect("sleep starts");
        let hold =
            PeerHold::at_accept(peer.id()).expect("a live peer older than the accept is held");
        let sleep =
            declare_binary(&usr(), std::path::Path::new("/usr/bin/sleep")).expect("sleep is plain");
        let other =
            declare_binary(&usr(), std::path::Path::new("/usr/bin/true")).expect("true is plain");
        assert!(
            hold.is_declared(&sleep).is_ok(),
            "the peer runs the declared binary"
        );
        assert!(
            hold.is_declared(&other).is_err(),
            "another declared binary is no seat"
        );
        peer.kill().expect("kill");
        peer.wait().expect("wait");
        assert!(
            hold.is_declared(&sleep).is_err(),
            "a peer that ended has no seat (no cache of an earlier yes)"
        );
    }

    #[test]
    fn a_process_that_is_not_there_cannot_be_held() {
        // pid 0 is no process; a number far above the maximum is none either
        assert!(PeerHold::at_accept(0).is_err());
        assert!(PeerHold::at_accept(4_000_000_000).is_err());
    }
}
