//! Elevation on Linux: ONE command per ask through polkit's `pkexec`, the person asked every time.
//!
//! Pattern: Strategy (the `Privilege` of the family Linux; the floor is in `fs_core_os::Privilege`: one command per ask, asked every
//! time, nothing cached, never silent). The program is a `TrustedProgram` (proved by `Places`); `pkexec` itself is a constant of this
//! crate and is started by its absolute path, never by a PATH search, with no shell and the arguments as separate values. Nothing here
//! reads the environment to decide anything: `pkexec` cleans the environment of the elevated program itself.

use std::ffi::OsString;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fs_core_os::{ElevatedRun, Ended, Finished, OsRefusal, Privilege, RunOutput, TailBuffer};

/// The tool, by its absolute path (a constant of this crate, never from data, argv or a search path).
pub const PKEXEC: &str = "/usr/bin/pkexec";

/// What `pkexec` says about itself (pkexec(1)): the person dismissed the dialog.
const DISMISSED: i32 = 126;
/// What `pkexec` says about itself (pkexec(1)): not authorized, or no authentication agent was there to ask.
const NOT_AUTHORIZED: i32 = 127;

/// How long one elevated run may take before the part ends it (the person's time at the dialog counts): a default, data of the caller
/// within the ceiling [`MAX_LIMIT`].
pub const DEFAULT_LIMIT: Duration = Duration::from_secs(600);
/// The compiled ceiling of a run: a limit above it is cut to it, so no data can make a run unbounded.
pub const MAX_LIMIT: Duration = Duration::from_secs(3600);
/// What the readers get after the run ended (or was ended) to hand over the last bytes; a child that keeps a pipe open past it is left.
const GRACE: Duration = Duration::from_millis(250);
/// How often the end of the run is looked at.
const POLL: Duration = Duration::from_millis(10);

/// Pattern: Strategy - the polkit way to ask the person for more rights, with a time bound.
#[derive(Clone, Copy, Debug)]
pub struct Pkexec {
    limit: Duration,
}

impl Pkexec {
    /// `pkexec` with the time bound `limit` (cut to [`MAX_LIMIT`]; zero is read as one second, never as no bound).
    #[must_use]
    pub fn with_limit(limit: Duration) -> Self {
        Self {
            limit: limit.clamp(Duration::from_secs(1), MAX_LIMIT),
        }
    }

    /// The time bound of one run.
    #[must_use]
    pub fn limit(&self) -> Duration {
        self.limit
    }
}

impl Default for Pkexec {
    fn default() -> Self {
        Self::with_limit(DEFAULT_LIMIT)
    }
}

/// The command line of one elevation: the program, then its arguments, as separate values (no shell, nothing joined into text).
#[must_use]
pub fn command_line(run: &ElevatedRun) -> Vec<OsString> {
    let mut line = vec![run.program().identity().path().as_os_str().to_owned()];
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
    for name in fs_core_os::START_ENV {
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
        let seen = std::fs::symlink_metadata(run.program().identity().path())
            .map_err(|_| OsRefusal::cannot_prove("the program cannot be looked at"))?;
        crate::identity::same_file(run.program().identity(), &seen)?;
        run_bounded(pkexec_command(run), self.limit)
    }
}

/// Runs `command` for at most `limit` and answers how it ended with ONE bounded tail of stdout and stderr (for people only: in memory,
/// bounded while reading, drained so the program never blocks on a full pipe). Past `limit` the child is killed and the answer is
/// [`Ended::TimedOut`], never a plain failure; the reading stops at the bound too, so a child that keeps a pipe open (or hands it to a
/// grandchild) cannot hold the caller. Honest limit: a user cannot kill a child that runs as root, so for `pkexec` the kill ends the
/// `pkexec` process of the user and the elevated child may outlive it (card).
///
/// # Errors
/// The command could not be started or waited for; `pkexec`'s own refusal codes (dismissed, not authorized).
pub fn run_bounded(mut command: Command, limit: Duration) -> Result<Finished, OsRefusal> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|_| OsRefusal::cannot_prove("pkexec could not be started"))?;
    let tail = Arc::new(Mutex::new(TailBuffer::new()));
    let (done, readers) = mpsc::channel();
    let mut count = 0_usize;
    if let Some(pipe) = child.stdout.take() {
        count += 1;
        reader(pipe, &tail, &done);
    }
    if let Some(pipe) = child.stderr.take() {
        count += 1;
        reader(pipe, &tail, &done);
    }
    drop(done);
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(_) => return Err(OsRefusal::cannot_prove("pkexec could not be waited for")),
        }
    };
    // Reading stops a grace after the end of the run (a normal exit and the kill alike): what a reader has not delivered by then is left
    // (the reader ends by itself at the end of its pipe), so a grandchild that holds a pipe never holds the caller up to the limit.
    let until = Instant::now() + GRACE;
    for _ in 0..count {
        let wait = until.saturating_duration_since(Instant::now());
        if readers.recv_timeout(wait).is_err() {
            break;
        }
    }
    let output = tail
        .lock()
        .map_or_else(|_| RunOutput::empty(), |t| t.finish());
    match status {
        Some(status) => Ok(Finished::new(
            outcome(status.code())?,
            status.code(),
            output,
        )),
        None => Ok(Finished::new(Ended::TimedOut, None, output)),
    }
}

/// One reader thread: drains `pipe` into `into` and tells `done` when its pipe has ended.
fn reader(
    pipe: impl Read + Send + 'static,
    into: &Arc<Mutex<TailBuffer>>,
    done: &mpsc::Sender<()>,
) {
    let into = Arc::clone(into);
    let done = done.clone();
    std::thread::spawn(move || {
        drain(Some(pipe), &into);
        let _ = done.send(());
    });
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
