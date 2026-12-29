//! Rows of the Linux process query over a `/proc` folder the test builds (no real process is looked at).
//!
//! Pattern: Test Double - a pretended `/proc` folder made in a test folder, so no real process is looked at.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use fs_core_os::{InstallScope, PackageFiles, ProcessesPart as _, Running};

use super::ProcessQuery;

/// A fake `/proc` below `root` with the folder `self` (the own user) and the pid folders `pids`, each with `exe` pointing at the target.
fn proc_with(root: &Path, pids: &[(&str, &Path)]) -> PathBuf {
    let proc = root.join("proc");
    std::fs::create_dir_all(proc.join("self")).unwrap();
    for (pid, exe) in pids {
        std::fs::create_dir_all(proc.join(pid)).unwrap();
        symlink(exe, proc.join(pid).join("exe")).unwrap();
    }
    proc
}

fn files(paths: &[&Path]) -> PackageFiles {
    PackageFiles::new(
        paths.iter().map(|p| p.to_path_buf()).collect(),
        InstallScope::System,
    )
    .unwrap()
}

fn program(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::write(&path, b"program").unwrap();
    path
}

#[test]
fn a_process_that_runs_a_file_of_the_package_is_yes() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    let other = program(dir.path(), "other");
    let proc = proc_with(dir.path(), &[("100", &other), ("200", &ours)]);
    let query = ProcessQuery::at(&proc, 100);
    assert_eq!(query.running(&files(&[&ours])), Running::Yes);
}

#[test]
fn a_process_that_runs_the_old_file_of_an_updated_package_is_yes() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    // the kernel writes `<path> (deleted)` behind a file replaced since the start
    let gone = PathBuf::from(format!("{} (deleted)", ours.display()));
    let proc = proc_with(dir.path(), &[("100", &gone)]);
    let query = ProcessQuery::at(&proc, 100);
    assert_eq!(query.running(&files(&[&ours])), Running::Yes);
}

#[test]
fn a_package_file_that_is_a_link_is_found_when_the_process_runs_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let target = program(dir.path(), "tool-1.2");
    let link = dir.path().join("tool");
    symlink(&target, &link).unwrap();
    let proc = proc_with(dir.path(), &[("100", &target)]);
    let query = ProcessQuery::at(&proc, 100);
    assert_eq!(query.running(&files(&[&link])), Running::Yes);
}

#[test]
fn when_every_process_was_looked_at_and_none_runs_a_file_the_answer_is_no() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    let other = program(dir.path(), "other");
    let proc = proc_with(dir.path(), &[("100", &other)]);
    let query = ProcessQuery::at(&proc, 100);
    assert_eq!(query.running(&files(&[&ours])), Running::No);
}

#[test]
fn an_empty_list_a_missing_proc_and_a_process_that_cannot_be_read_are_unknown_never_no() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    let proc = proc_with(dir.path(), &[]);
    assert_eq!(
        ProcessQuery::at(&proc, 100).running(&files(&[])),
        Running::Unknown
    );
    let nowhere = dir.path().join("nowhere");
    assert_eq!(
        ProcessQuery::at(&nowhere, 100).running(&files(&[&ours])),
        Running::Unknown
    );
    // `exe` that is no link cannot be read as one: the process is blind, and nothing matched
    std::fs::create_dir_all(proc.join("300/exe")).unwrap();
    assert_eq!(
        ProcessQuery::at(&proc, 100).running(&files(&[&ours])),
        Running::Unknown
    );
}

#[test]
fn a_run_past_the_ceiling_is_unknown_unless_a_process_matched_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    let other = program(dir.path(), "other");
    let proc = proc_with(
        dir.path(),
        &[("100", &other), ("101", &other), ("102", &other)],
    );
    assert_eq!(
        ProcessQuery::at(&proc, 2).running(&files(&[&ours])),
        Running::Unknown
    );
    assert_eq!(
        ProcessQuery::at(&proc, 3).running(&files(&[&ours])),
        Running::No
    );
}

#[test]
fn entries_that_are_no_process_numbers_are_not_looked_at() {
    let dir = tempfile::tempdir().unwrap();
    let ours = program(dir.path(), "ours");
    let proc = proc_with(dir.path(), &[]);
    std::fs::create_dir_all(proc.join("sys")).unwrap();
    std::fs::create_dir_all(proc.join("1x")).unwrap();
    assert_eq!(
        ProcessQuery::at(&proc, 1).running(&files(&[&ours])),
        Running::No
    );
}
