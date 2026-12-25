//! Elevation on Linux: ONE command per ask through polkit's `pkexec`, the person asked every time.
//!
//! Pattern: Strategy (the `Privilege` of the family Linux; the floor is in `fs_kernel_os::Privilege`: one command per ask, asked every
//! time, nothing cached, never silent). The program is a `TrustedProgram` (proved by `Places`); `pkexec` itself is a constant of this
//! crate and is started by its absolute path, never by a PATH search, with no shell and the arguments as separate values. Nothing here
//! reads the environment to decide anything: `pkexec` cleans the environment of the elevated program itself.

use std::ffi::OsString;
use std::process::{Command, Stdio};

use fs_kernel_os::{ElevatedRun, Ended, Finished, OsRefusal, Privilege, RunOutput, TailBuffer};
use std::io::Read;
use std::sync::{Arc, Mutex};

/// The tool, by its absolute path (a constant of this crate, never from data, argv or a search path).
pub const PKEXEC: &str = "/usr/bin/pkexec";

/// What `pkexec` says about itself (pkexec(1)): the person dismissed the dialog.
const DISMISSED: i32 = 126;
/// What `pkexec` says about itself (pkexec(1)): not authorized, or no authentication agent was there to ask.
const NOT_AUTHORIZED: i32 = 127;

/// Pattern: Strategy - the polkit way to ask the person for more rights.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pkexec;

/// The command line of one elevation: the program, then its arguments, as separate values (no shell, nothing joined into text).
#[must_use]
pub fn command_line(run: &ElevatedRun) -> Vec<OsString> {
    let mut line = vec![run.program().path().as_os_str().to_owned()];
    line.extend(run.arguments().iter().cloned());
    line
}

/// What an exit code of `pkexec` means. Honest limit: a program that itself exits with 126 or 127 reads like the dialog answers
/// (pkexec(1) has no other channel); both are refusals, so the only error is to refuse a run that did run.
///
/// # Errors
/// The person dismissed the dialog, or was not authorized: nothing ran.
pub fn outcome(code: Option<i32>) -> Result<Ended, OsRefusal> {
    match code {
        Some(0) => Ok(Ended::Succeeded),
        Some(DISMISSED) => Err(OsRefusal::cancelled()),
        Some(NOT_AUTHORIZED) => Err(OsRefusal::forbidden(
            "not authorized, or no authentication agent was there to ask",
        )),
        // Any other code, or ended by a signal (no code): the run did not finish well, which is not a success.
        Some(_) | None => Ok(Ended::Failed),
    }
}

/// The command that runs `pkexec` for `run` (card K4): the environment of the caller is CLEARED and only what the prompt needs is passed
/// (the session names of `START_ENV`: the prompt finds its agent through them) with a fixed `PATH`; the program and its arguments are
/// separate values, the program is an absolute path of a proved file (an option can never be read from it), no input. `pkexec` itself
/// cleans the environment of the elevated program again.
///
/// # Panics
/// Never for an `ElevatedRun` (its command line always has the program).
#[must_use]
pub fn pkexec_command(run: &ElevatedRun) -> Command {
    let mut line = command_line(run).into_iter();
    let program = line.next().expect("a command line has a program");
    let mut command = Command::new(PKEXEC);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .arg(program)
        .args(line)
        .stdin(Stdio::null());
    for name in fs_kernel_os::START_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

impl Privilege for Pkexec {
    fn ask(&self, run: &ElevatedRun) -> Result<Finished, OsRefusal> {
        // The file that was checked is the file that is run: compared right before the run (pkexec resolves the path itself, so a swap
        // in the tiny gap after this look cannot be closed from here: card), and a proof without a file never runs.
        let seen = std::fs::symlink_metadata(run.program().path())
            .map_err(|_| OsRefusal::cannot_prove("the program cannot be looked at"))?;
        crate::identity::same_file(run.program().identity(), &seen)?;
        let mut command = pkexec_command(run);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|_| OsRefusal::cannot_prove("pkexec could not be started"))?;
        // The output is for people only: ONE bounded tail of both pipes in memory, bounded while reading, drained so the program never
        // blocks on a full pipe (stderr on its own thread, stdout here; the lines of the two may interleave).
        let tail = Arc::new(Mutex::new(TailBuffer::new()));
        let stderr = child.stderr.take();
        let other = Arc::clone(&tail);
        let reader = std::thread::spawn(move || drain(stderr, &other));
        drain(child.stdout.take(), &tail);
        let _ = reader.join();
        let status = child
            .wait()
            .map_err(|_| OsRefusal::cannot_prove("pkexec could not be waited for"))?;
        let ended = outcome(status.code())?;
        let output = tail
            .lock()
            .map_or_else(|_| RunOutput::empty(), |t| t.finish());
        Ok(Finished::new(ended, status.code(), output))
    }
}

/// Reads `from` to its end into `into`; an unreadable pipe ends the reading with what was read so far.
fn drain(from: Option<impl Read>, into: &Mutex<TailBuffer>) {
    let Some(mut from) = from else { return };
    let mut chunk = [0_u8; 1024];
    while let Ok(n) = from.read(&mut chunk) {
        if n == 0 {
            break;
        }
        if let Ok(mut buffer) = into.lock() {
            buffer.push(&chunk[..n]);
        }
    }
}
