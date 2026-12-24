//! Processes on Linux: start, start detached, stop, and the process list.
//!
//! Pattern: Strategy (the `Processes` of the family Linux). Floors of `fs_kernel_os::Processes`: a program starts as the session person
//! and never as root; only a program of ours (`ProgramOrigin::Ours`) starts, never a tool of the system; the arguments are separate
//! values (no shell); an unreadable process list is `Unknown` (counts as yes), never a guess of `No`.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use crate::session::is_this_person;
use fs_kernel_os::{
    Ended, LogFile, OsRefusal, PackageFiles, ProcessHandle, ProcessId, Processes, ProgramOrigin,
    Running, START_ENV, SessionPerson, Started, TrustedProgram,
};
use rustix::process::{Pid, PidfdFlags, Signal};

/// Pattern: Strategy - the processes of a Linux system, for the user this process runs as.
#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxProcesses;

fn check_start(program: &TrustedProgram, person: &SessionPerson) -> Result<(), OsRefusal> {
    if program.origin() != ProgramOrigin::Ours {
        return Err(OsRefusal::forbidden(
            "a tool of the system is never a person's program",
        ));
    }
    is_this_person(person)
}

/// The fixed `PATH` of a started program (the caller's is never handed on).
const FIXED_PATH: &str = "/usr/bin:/bin";

/// Opens the program FILE and checks the facts of the OPEN file (not of a path looked up again): a regular file, not writable by group
/// or others. The program then runs from this very file through `/proc/self/fd/<n>`, so the file that was checked is the file that runs.
fn open_checked(program: &TrustedProgram) -> Result<fs::File, OsRefusal> {
    let file = fs::File::open(program.path()).map_err(|e| {
        OsRefusal::failed(&format!("the program cannot be opened ({:?})", e.kind()))
    })?;
    let meta = file
        .metadata()
        .map_err(|_| OsRefusal::cannot_prove("the program cannot be looked at"))?;
    if !meta.is_file() {
        return Err(OsRefusal::forbidden("the program is not a regular file"));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(OsRefusal::forbidden("the program is writable by others"));
    }
    // The file that was CHECKED is the file that runs: the opened file must be the one the proof read (device and inode). A program
    // made up without an identity, or a file swapped after the check, never starts.
    crate::identity::same_file(program.identity(), &meta)?;
    require_binary(&file)?;
    Ok(file)
}

/// Programs are BINARIES only (card N5): a `#!` script run through `/proc/self/fd/<n>` fails when the fd is close-on-exec (the
/// interpreter would be given a path that is gone), and an interpreter chosen by the file's first line is a second program nobody proved.
/// The ELF magic is read from the OPENED file (no change of its position).
fn require_binary(file: &fs::File) -> Result<(), OsRefusal> {
    use std::os::unix::fs::FileExt as _;
    let mut magic = [0_u8; 4];
    match file.read_exact_at(&mut magic, 0) {
        Ok(()) if magic == *b"\x7fELF" => Ok(()),
        Ok(()) => Err(OsRefusal::forbidden(
            "only a binary program starts (no script, no interpreter)",
        )),
        Err(_) => Err(OsRefusal::cannot_prove("the program cannot be read")),
    }
}

/// Pattern: Proxy - the pidfd of one started process (the process itself, not its number) and the child that collects its end.
struct LinuxHandle {
    pidfd: OwnedFd,
    child: Mutex<Option<Child>>,
}

impl LinuxHandle {
    /// `Yes` while the child has not ended; asking collects its end (so the number cannot be reused behind our back).
    fn state(&self) -> Running {
        let mut guard = self.child.lock().expect("the child record");
        match guard.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => Running::Yes,
            Some(Ok(Some(_))) | None => Running::No,
            Some(Err(_)) => Running::Unknown,
        }
    }
}

impl ProcessHandle for LinuxHandle {
    fn alive(&self) -> Running {
        self.state()
    }

    fn stop(&self) -> Result<Ended, OsRefusal> {
        // A process that is gone is never signalled (the number may be somebody else's by now); the handle would answer ESRCH anyway.
        if self.state() == Running::No {
            return Ok(Ended::Succeeded);
        }
        match rustix::process::pidfd_send_signal(&self.pidfd, Signal::TERM) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(Ended::Succeeded),
            Err(_) => Err(OsRefusal::failed("the stop request could not be sent")),
        }
    }
}

impl Drop for LinuxHandle {
    fn drop(&mut self) {
        // The program goes on when the owner of the handle ends; its end is collected, so no zombie stays.
        if let Some(mut child) = self.child.lock().ok().and_then(|mut g| g.take())
            && matches!(child.try_wait(), Ok(None))
        {
            std::thread::spawn(move || drop(child.wait()));
        }
    }
}

fn spawn(
    program: &TrustedProgram,
    arguments: &[OsString],
    person: &SessionPerson,
    log: Option<&LogFile>,
) -> Result<Started, OsRefusal> {
    check_start(program, person)?;
    let file = open_checked(program)?;
    let mut command = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
    command
        .arg0(program.path())
        .args(arguments)
        .env_clear()
        .env("PATH", FIXED_PATH)
        .stdin(Stdio::null());
    match log {
        Some(log) => {
            let out = log
                .open_append()
                .map_err(|_| OsRefusal::failed("the log file cannot be opened"))?;
            let err = out
                .try_clone()
                .map_err(|_| OsRefusal::failed("the log file cannot be shared"))?;
            command.stdout(out).stderr(err);
        }
        None => {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    for name in START_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    // SAFETY: `setsid` is a plain system call (async-signal-safe), the only thing run between fork and exec. A new session: no
    // terminal, and no signal of the caller's group (Ctrl-C of a window) reaches the program.
    unsafe {
        command.pre_exec(|| {
            rustix::process::setsid()?;
            Ok(())
        });
    }
    let child = command.spawn().map_err(|e| {
        OsRefusal::failed(&format!(
            "the program could not be started ({:?})",
            e.kind()
        ))
    })?;
    drop(file);
    let id = child.id();
    // The handle is taken while the child is not collected yet: the number cannot be anybody else's.
    let pid = i32::try_from(id)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| OsRefusal::failed("not a process number"))?;
    let pidfd = rustix::process::pidfd_open(pid, PidfdFlags::empty())
        .map_err(|_| OsRefusal::failed("the process cannot be held by a handle"))?;
    let handle = LinuxHandle {
        pidfd,
        child: Mutex::new(Some(child)),
    };
    Ok(Started::new(
        ProcessId(id),
        person.clone(),
        Box::new(handle),
    ))
}

/// Whether the program file `exe` (as `/proc/<pid>/exe` says it) is one of `files`. A process that still runs the OLD file of an
/// updated package reads `<path> (deleted)`: that is the package's file too (the very case `running` exists for), so the suffix is
/// stripped before the comparison (M2 of Advisor3).
fn matches_files(exe: &Path, files: &[std::path::PathBuf]) -> bool {
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    // On the BYTES: a path that is not UTF-8 stays what it is (no lossy change).
    let bytes = exe.as_os_str().as_bytes();
    let path = bytes.strip_suffix(b" (deleted)").map_or_else(
        || exe.to_path_buf(),
        |name| std::path::PathBuf::from(std::ffi::OsString::from_vec(name.to_vec())),
    );
    files.contains(&path)
}

/// The device and inode of every file of the package that can be looked at (what the file IS, not what it is called): a package file that is a
/// LINK (`/usr/bin/tool` -> `tool-1.2`) is run as its target, which `/proc/<pid>/exe` names, so the paths alone would miss it (A2 of the
/// package-system ruling: compare the resolved files).
fn identities(files: &[std::path::PathBuf]) -> Vec<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    files
        .iter()
        .filter_map(|file| fs::metadata(file).ok())
        .map(|meta| (meta.dev(), meta.ino()))
        .collect()
}

/// Whether the file behind `/proc/<pid>/exe` is one of `files`, by its name or by the file it is; `None` when it cannot be read.
fn runs_one_of(
    pid_dir: &Path,
    files: &[std::path::PathBuf],
    identities: &[(u64, u64)],
) -> Option<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let exe_path = pid_dir.join("exe");
    match fs::read_link(&exe_path) {
        Ok(exe) => {
            if matches_files(&exe, files) {
                return Some(true);
            }
            // The running image itself (the `exe` link is followed): a file that was replaced keeps its old identity until the process ends.
            Some(
                fs::metadata(&exe_path)
                    .is_ok_and(|meta| identities.contains(&(meta.dev(), meta.ino()))),
            )
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false), // gone, or a kernel thread: no program file
        Err(_) => None,
    }
}

impl Processes for LinuxProcesses {
    fn start(
        &self,
        program: &TrustedProgram,
        arguments: &[OsString],
        person: &SessionPerson,
        log: Option<&LogFile>,
    ) -> Result<Started, OsRefusal> {
        spawn(program, arguments, person, log)
    }

    fn running(&self, files: &PackageFiles) -> Running {
        let Ok(list) = fs::read_dir("/proc") else {
            return Running::Unknown;
        };
        let identities = identities(files.paths());
        let mut unreadable = false;
        for entry in list.flatten() {
            let is_pid = entry
                .file_name()
                .to_str()
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if !is_pid {
                continue;
            }
            match runs_one_of(&entry.path(), files.paths(), &identities) {
                Some(true) => return Running::Yes,
                Some(false) => {}
                None => unreadable = true,
            }
        }
        // A process whose program file cannot be read could be the package: that is unknown, never no (fail closed).
        if unreadable {
            Running::Unknown
        } else {
            Running::No
        }
    }
}

#[cfg(test)]
mod binary_tests;
