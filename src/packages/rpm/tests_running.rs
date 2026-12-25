//! Pattern: Test Fixture - whether a program of a package runs: the files of `rpm -ql` against the executables of the processes.
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use fs_kernel_os::Running;

use crate::packages::rpm::processes;
use crate::packages::rpm::test_kit::{Bench, name};

/// A folder of processes: `<pid>/exe` links to the named executables (a link to nothing is a process like any other).
fn proc_with(exes: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (pid, exe) in exes {
        fs::create_dir(dir.path().join(pid)).unwrap();
        symlink(exe, dir.path().join(pid).join("exe")).unwrap();
    }
    fs::create_dir(dir.path().join("self-not-a-pid")).unwrap();
    dir
}

fn files(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn a_process_that_runs_a_file_of_the_package_says_yes() {
    let proc = proc_with(&[("10", "/usr/bin/other"), ("11", "/usr/bin/fs-tasks")]);
    let package = files(&["/usr/share/doc/tasks", "/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::Yes);
}

#[test]
fn a_file_replaced_since_the_start_is_still_the_same_program() {
    let proc = proc_with(&[("11", "/usr/bin/fs-tasks (deleted)")]);
    let package = files(&["/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::Yes);
}

#[test]
fn no_process_of_the_package_says_no() {
    let proc = proc_with(&[("10", "/usr/bin/other")]);
    let package = files(&["/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::No);
}

/// A process without a readable executable: `<pid>/cmdline` holds `words` (NUL separated), or is missing (`None`) and the folder
/// cannot be read, as another user's process cannot.
fn blind_process(dir: &Path, pid: &str, words: Option<&str>) {
    fs::create_dir(dir.join(pid)).unwrap();
    if let Some(words) = words {
        fs::write(dir.join(pid).join("cmdline"), words).unwrap();
    } else {
        // a `cmdline` that is a folder cannot be read as a file, like a file the person may not open
        fs::create_dir(dir.join(pid).join("cmdline")).unwrap();
    }
}

#[test]
fn a_process_with_no_readable_executable_is_matched_by_the_first_word_of_its_command_line() {
    let proc = proc_with(&[("10", "/usr/bin/other")]);
    blind_process(proc.path(), "20", Some("/usr/bin/fs-tasks\0--serve\0"));
    let package = files(&["/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::Yes);
    // started through the PATH: the bare name
    let bare = proc_with(&[]);
    blind_process(bare.path(), "21", Some("fs-tasks\0"));
    assert_eq!(processes::running(&package, bare.path()), Running::Yes);
}

#[test]
fn a_process_with_neither_readable_makes_the_answer_unknown_unless_another_says_yes() {
    let proc = proc_with(&[("10", "/usr/bin/other")]);
    blind_process(proc.path(), "20", None);
    let package = files(&["/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::Unknown);
    symlink("/usr/bin/fs-tasks", {
        fs::create_dir(proc.path().join("30")).unwrap();
        proc.path().join("30").join("exe")
    })
    .unwrap();
    assert_eq!(processes::running(&package, proc.path()), Running::Yes);
}

#[test]
fn a_kernel_thread_with_no_command_line_runs_no_file_and_does_not_blind_the_answer() {
    let proc = proc_with(&[("10", "/usr/bin/other")]);
    blind_process(proc.path(), "2", Some(""));
    let package = files(&["/usr/bin/fs-tasks"]);
    assert_eq!(processes::running(&package, proc.path()), Running::No);
}

#[test]
fn nothing_to_compare_or_no_list_of_processes_is_unknown_never_no() {
    let proc = proc_with(&[("10", "/usr/bin/other")]);
    assert_eq!(processes::running(&[], proc.path()), Running::Unknown);
    let package = files(&["/usr/bin/fs-tasks"]);
    let nowhere = Path::new("/this/folder/does/not/exist");
    assert_eq!(processes::running(&package, nowhere), Running::Unknown);
}

/// The object whose processes are the folder `proc`.
fn watching(proc: &Path) -> Bench {
    let proc = proc.to_owned();
    Bench::built(move |rpm| rpm.looking_at(&proc))
}

#[test]
fn the_question_answers_from_the_files_of_the_installed_package() {
    let proc = proc_with(&[("11", "/usr/bin/fs-tasks")]);
    let bench = watching(proc.path());
    bench.set(|s| s.listing = (0, "/usr/bin/fs-tasks\n/usr/share/x\n".to_owned()));
    assert_eq!(bench.rpm().running(&name()), Ok(Running::Yes));
    let empty = proc_with(&[]);
    let calm = watching(empty.path());
    calm.set(|s| s.listing = (0, "/usr/bin/fs-tasks\n".to_owned()));
    assert_eq!(calm.rpm().running(&name()), Ok(Running::No));
    // a package rpm does not know cannot be listed: a refusal, never no
    calm.set(|s| s.listing = (1, String::new()));
    assert!(calm.rpm().running(&name()).is_err());
}
