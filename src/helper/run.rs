//! One run of a verified plan: the order that makes the helper safe. The plan bytes arrive already verified by the door (signature, and the id
//! asked for); this function checks them against the machine, claims the nonce BEFORE anything runs, and runs the steps one by one, each as a
//! command built by [`command_for`](super::command_for) and started through a [`Runner`].
//!
//! Pattern: Template Method (check, claim, copy, run, remove the copy) with a Strategy for starting the command.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fs_core_os::{InstallPlan, PlanId, PlanStep, UserId};
use fs_core_time::{BootId, Ticks};

use super::{
    Installed, Ledger, Reason, check_plan, command_for, copy_staged, installs_command,
    name_query_command,
};

/// The places and users of one run; production values are the constants of the binary, rows use their own folders.
#[derive(Debug, Clone)]
pub struct Places {
    /// The root-owned ledger folder of used nonces.
    pub ledger: PathBuf,
    /// The root-owned folder that holds one file per package our plans installed (a remove may name only those).
    pub installed: PathBuf,
    /// The root-owned folder the copies of staged files are made in.
    pub copies: PathBuf,
    /// The private staging folder of the person (owned by `person`).
    pub staging: PathBuf,
    /// The user id of the person who asked.
    pub person: u32,
    /// The user id that must own the ledger and the copies (root in production).
    pub root: u32,
}

/// Starts ONE command line (program first) and says whether it succeeded. A fake of the rows and [`ProcessRunner`] implement it.
pub trait Runner {
    /// Runs `line`.
    ///
    /// # Errors
    /// `Io` when it could not be started or waited for or ran too long; `Ok(false)` when it ended with a failure.
    fn run(&self, line: &[OsString]) -> Result<bool, Reason>;

    /// Runs `line` and answers what it wrote to standard output (at most [`QUERY_MAX_BYTES`]); a failing command is an error.
    ///
    /// # Errors
    /// `Io` when it could not be started, ran too long, ended with a failure or wrote more than the bound.
    fn query(&self, line: &[OsString]) -> Result<Vec<u8>, Reason>;
}

/// The most bytes a query may answer (a package name is short).
pub const QUERY_MAX_BYTES: usize = 512;

/// The real runner: the program of the line with a CLEARED environment (a fixed `PATH` only), no input, bounded in time and killed when it
/// runs longer.
#[derive(Debug, Clone, Copy)]
pub struct ProcessRunner {
    limit: Duration,
}

impl ProcessRunner {
    /// A runner that gives a command `limit` and then kills it.
    #[must_use]
    pub const fn new(limit: Duration) -> Self {
        Self { limit }
    }
}

impl Runner for ProcessRunner {
    fn query(&self, line: &[OsString]) -> Result<Vec<u8>, Reason> {
        use std::io::Read as _;
        let (program, arguments) = line.split_first().ok_or(Reason::Io)?;
        let mut child = Command::new(program)
            .args(arguments)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Reason::Io)?;
        let pipe = child.stdout.take().ok_or(Reason::Io)?;
        // one more byte than the bound is read, then the pipe is dropped: a command that keeps writing gets a broken pipe and ends
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let read = pipe.take(QUERY_MAX_BYTES as u64 + 1).read_to_end(&mut out);
            (read.is_ok(), out)
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < self.limit => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    // too long: the command is killed, which closes the pipe and ends the reader
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(Reason::Io);
                }
            }
        };
        let (read_ok, out) = reader.join().map_err(|_| Reason::Io)?;
        if !read_ok || !status.success() || out.len() > QUERY_MAX_BYTES {
            return Err(Reason::Io);
        }
        Ok(out)
    }

    fn run(&self, line: &[OsString]) -> Result<bool, Reason> {
        let (program, arguments) = line.split_first().ok_or(Reason::Io)?;
        let mut child = Command::new(program)
            .args(arguments)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Reason::Io)?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status.success()),
                Ok(None) if started.elapsed() < self.limit => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Reason::Io);
                }
            }
        }
    }
}

/// Runs the verified plan `bytes` that was asked for as `asked`, on a machine with boot id `boot` and boot-clock ticks `now`.
///
/// Order: parse, check (id, boot, expiry), claim the nonce in the root-owned ledger, then every step in turn (an install is copied first and the
/// tool gets the copy). The first failing step ends the run; the copies are removed. `Ok` means every step ended well.
///
/// # Errors
/// A [`Reason`] for the helper's log; the outward answer is always the one [`Refused`](super::Refused). A plan that does not parse is
/// `BadPlan`; a step that ends with a failure is `StepFailed`.
pub fn run_plan(
    bytes: &[u8],
    asked: &PlanId,
    boot: &BootId,
    now: Ticks,
    places: &Places,
    runner: &dyn Runner,
) -> Result<(), Reason> {
    let plan = InstallPlan::parse(bytes).map_err(|_| Reason::BadPlan)?;
    check_plan(&plan, bytes, asked, boot, now)?;
    if places.person == 0 || plan.user() != &UserId::from_unix_uid(places.person) {
        return Err(Reason::OtherUser);
    }
    // a staged file is named by the digest of its bytes and `.rpm`, nothing else (the convention of the installer that stages it)
    for step in plan.steps() {
        if let PlanStep::Install { digest, staged, .. } = step
            && staged.as_str() != format!("{digest}.rpm")
        {
            return Err(Reason::BadPlan);
        }
    }
    // after the plan is verified, parsed and is the person's own, its staged files are consumed whatever the run ends with
    let outcome = execute(&plan, now, places, runner);
    sweep_staged(&plan, places);
    outcome
}

/// Everything after the checks that need no file: the names of the removes, the nonce, the transactions.
fn execute(
    plan: &InstallPlan,
    now: Ticks,
    places: &Places,
    runner: &dyn Runner,
) -> Result<(), Reason> {
    let installed = Installed::open(&places.installed, places.root)?;
    for step in plan.steps() {
        if let PlanStep::Remove { name, .. } = step
            && !installed.contains(name)
        {
            return Err(Reason::NotOurs);
        }
    }
    Ledger::open(&places.ledger, places.root)?.claim(
        plan.nonce(),
        plan.expires().elapsed().as_secs(),
        now.elapsed().as_secs(),
    )?;
    let steps = plan.steps();
    let mut at = 0;
    while at < steps.len() {
        if matches!(steps[at], PlanStep::Install { .. }) {
            // every install of a run of installs goes to the tool in ONE transaction: the packages of a plan need each other
            let end = steps[at..]
                .iter()
                .position(|step| !matches!(step, PlanStep::Install { .. }))
                .map_or(steps.len(), |count| at + count);
            run_installs(&steps[at..end], places, runner, &installed)?;
            at = end;
        } else {
            let line = command_for(&steps[at], None).ok_or(Reason::BadPlan)?;
            if !runner.run(&line)? {
                return Err(Reason::StepFailed);
            }
            if let PlanStep::Remove { name, .. } = &steps[at] {
                installed.forget(name)?;
            }
            at += 1;
        }
    }
    Ok(())
}

/// Copies every staged file of `steps` (all installs), runs ONE transaction over the copies, removes the copies and records the names.
fn run_installs(
    steps: &[PlanStep],
    places: &Places,
    runner: &dyn Runner,
    installed: &Installed,
) -> Result<(), Reason> {
    let mut copies: Vec<super::StagedCopy> = Vec::new();
    for step in steps {
        let PlanStep::Install {
            digest,
            size,
            staged,
            ..
        } = step
        else {
            return Err(Reason::BadPlan);
        };
        match copy_staged(
            &places.staging,
            staged,
            digest,
            *size,
            places.person,
            &places.copies,
            places.root,
        ) {
            Ok(copy) => copies.push(copy),
            Err(reason) => {
                remove_copies(&copies);
                return Err(reason);
            }
        }
    }
    // the ledger records the name INSIDE the package, never the name the plan claims: a later `rpm -e` of a recorded name must name what
    // this plan installed
    for (step, copy) in steps.iter().zip(&copies) {
        let PlanStep::Install { name, .. } = step else {
            continue;
        };
        let measured = name_query_command(copy.path())
            .ok_or(Reason::BadPlan)
            .and_then(|line| runner.query(&line));
        let same = measured
            .as_ref()
            .is_ok_and(|bytes| bytes.as_slice() == name.to_string().as_bytes());
        if !same {
            remove_copies(&copies);
            return Err(if measured.is_ok() {
                Reason::BadPlan
            } else {
                Reason::Io
            });
        }
    }
    let paths: Vec<&std::path::Path> = copies.iter().map(super::StagedCopy::path).collect();
    let Some(line) = installs_command(&paths) else {
        remove_copies(&copies);
        return Err(Reason::BadPlan);
    };
    let ended = runner.run(&line);
    remove_copies(&copies);
    if !ended? {
        return Err(Reason::StepFailed);
    }
    for step in steps {
        if let PlanStep::Install { name, .. } = step {
            installed.record(name)?;
        }
    }
    Ok(())
}

fn remove_copies(copies: &[super::StagedCopy]) {
    for copy in copies {
        let _ = std::fs::remove_file(copy.path());
    }
}

/// Removes the staged files the plan names from the staging folder of the person (best effort, by name below the opened folder, never
/// following a link): a plan is consumed once, so what it staged is not left behind.
fn sweep_staged(plan: &InstallPlan, places: &Places) {
    let Ok(folder) = super::ledger::open_private_folder(&places.staging, places.person) else {
        return;
    };
    for step in plan.steps() {
        if let PlanStep::Install { staged, .. } = step {
            let _ = rustix::fs::unlinkat(&folder, staged.as_str(), rustix::fs::AtFlags::empty());
        }
    }
}
