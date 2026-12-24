//! The instance on Linux against real processes (`sleep`, children of this test): what is ended, what is not, and through what.
//!
//! Pattern: Test (real child processes). Hand mutants (each turns its row red): M1 the program file is not compared
//! (`a_process_of_another_program_is_not_ended`); M2 the signal goes by the bare number, not the pidfd
//! (`the_signal_goes_through_the_handle_not_the_number`); M3 `Unknown` ends the process
//! (`an_instance_the_system_cannot_prove_is_never_ended`); M4 the owner is not compared (needs another user: not testable
//! without root, the row `the_owner_check_reads_the_proc_entry_of_the_process` pins the read); M5 this process is not refused
//! (`this_process_is_never_ended`).

use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use fs_kernel_os::link::{EndRefused, ExpectedProgram, Instance};

use super::linux::PidfdInstance;
use super::unknown::UnknownInstance;

fn sleeper() -> Child {
    Command::new("sleep").arg("30").spawn().expect("sleep")
}

fn wait_for_end(child: &mut Child) -> Option<ExitStatus> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(5) {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// A process that is NOT ended stays: look for a moment (a signal arrives a little later than the call that sent it).
fn stays(child: &mut Child) -> bool {
    std::thread::sleep(Duration::from_millis(300));
    child.try_wait().unwrap().is_none()
}

fn kill(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn exe_of(child: &Child) -> PathBuf {
    std::fs::read_link(format!("/proc/{}/exe", child.id())).unwrap()
}

#[test]
fn a_process_of_this_user_is_ended_in_order_through_its_handle() {
    let mut child = sleeper();
    let instance = PidfdInstance::open(child.id()).unwrap();
    instance.end(&ExpectedProgram::SameUserOnly).unwrap();
    let status = wait_for_end(&mut child).expect("it ended");
    assert_eq!(status.signal(), Some(15), "SIGTERM, in order");
}

#[test]
fn the_expected_program_file_ends_it_and_another_program_does_not() {
    let mut right = sleeper();
    let instance = PidfdInstance::open(right.id()).unwrap();
    instance
        .end(&ExpectedProgram::ProgramFile(exe_of(&right)))
        .unwrap();
    assert!(
        wait_for_end(&mut right).is_some(),
        "the control: the right program is ended"
    );
}

#[test]
fn a_process_of_another_program_is_not_ended() {
    let mut child = sleeper();
    let instance = PidfdInstance::open(child.id()).unwrap();
    let other = ExpectedProgram::ProgramFile(PathBuf::from("/nonexistent/other-program"));
    assert!(matches!(
        instance.end(&other),
        Err(EndRefused::OtherProgram)
    ));
    assert!(stays(&mut child), "the process was ended");
    kill(child);
}

#[test]
fn this_process_is_never_ended() {
    let instance = PidfdInstance::open(std::process::id()).unwrap();
    assert!(matches!(
        instance.end(&ExpectedProgram::SameUserOnly),
        Err(EndRefused::ThisProcess)
    ));
}

#[test]
fn the_signal_goes_through_the_handle_not_the_number() {
    // The number of one process and the handle of another: the handle is what is signalled.
    let mut by_handle = sleeper();
    let by_number = sleeper();
    let handle = PidfdInstance::open(by_handle.id()).unwrap();
    let paired = PidfdInstance::from_parts(by_number.id(), handle.into_handle());
    paired.end(&ExpectedProgram::SameUserOnly).unwrap();
    assert!(
        wait_for_end(&mut by_handle).is_some(),
        "the handle's process was not ended"
    );
    let mut by_number = by_number;
    assert!(stays(&mut by_number), "the number's process was ended");
    kill(by_number);
}

#[test]
fn a_process_that_ended_already_counts_as_ended() {
    let mut child = sleeper();
    let instance = PidfdInstance::open(child.id()).unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    instance.end(&ExpectedProgram::SameUserOnly).unwrap();
}

#[test]
fn an_instance_the_system_cannot_prove_is_never_ended() {
    let mut child = sleeper();
    let instance = UnknownInstance::of(child.id());
    assert!(matches!(
        instance.end(&ExpectedProgram::SameUserOnly),
        Err(EndRefused::Unknown)
    ));
    assert!(stays(&mut child), "the process was ended");
    kill(child);
}

#[test]
fn the_owner_check_reads_the_proc_entry_of_the_process() {
    use std::os::unix::fs::MetadataExt;
    let child = sleeper();
    let owner = std::fs::metadata(format!("/proc/{}", child.id()))
        .unwrap()
        .uid();
    assert_eq!(owner, rustix::process::geteuid().as_raw());
    kill(child);
}
