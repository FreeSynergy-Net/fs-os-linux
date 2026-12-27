//! Pattern: Test Double - taking a package away: the link and the versions go, a running program stays, bad names are refused.
#![cfg(unix)] // symbolic links of Unix: Windows port open

use std::fs;
use std::path::{Path, PathBuf};

use fs_core_os::{Native, OsRefusalKind};
use fs_core_value::Version;

use super::test_kit::{Agrees, Busy, Idle, bytes, name, put, tar_gz};
use super::{ManifestStore, RemoveError, TarGz, remove};

fn installed(tmp: &Path) -> PathBuf {
    let root = tmp.join("root");
    put(&root, "tasks", Version::new(1, 0, 0), &bytes("v1")).unwrap();
    root
}

#[test]
fn remove_takes_link_and_versions_away() {
    let tmp = tempfile::tempdir().unwrap();
    let root = installed(tmp.path());
    remove(&root, "tasks", &Idle).unwrap();
    assert!(fs::symlink_metadata(root.join("current/tasks")).is_err());
    assert!(!root.join("packages/tasks").exists());
    assert_eq!(
        remove(&root, "tasks", &Idle),
        Err(RemoveError::NotInstalled)
    );
}

#[test]
fn a_running_program_is_not_removed_and_bad_names_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = installed(tmp.path());
    assert_eq!(remove(&root, "tasks", &Busy), Err(RemoveError::Running));
    assert!(root.join("current/tasks/bin/prog").exists());
    assert_eq!(remove(&root, "../x", &Idle), Err(RemoveError::BadName));
}

#[test]
fn the_kind_removes_through_the_rules_and_forgets_the_list() {
    let tmp = tempfile::tempdir().unwrap();
    let root = installed(tmp.path());
    let tasks = name("tasks");
    let busy = Native::new(TarGz::new(&root, Box::new(Busy)));
    let told = busy.remove(&tasks, &Agrees).unwrap_err();
    assert_eq!(
        (told.kind(), told.detail()),
        (OsRefusalKind::Forbidden, "running")
    );
    let backend = tar_gz(&root);
    backend.remove(&tasks, &Agrees).unwrap();
    assert_eq!(
        ManifestStore::new(&root).names().unwrap(),
        Vec::<String>::new()
    );
    // asked again: nothing is installed
    let told = backend.remove(&tasks, &Agrees).unwrap_err();
    assert_eq!(told.kind(), OsRefusalKind::NotFound);
}
