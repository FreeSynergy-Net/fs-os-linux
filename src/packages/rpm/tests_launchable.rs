//! Pattern: Test Fixture - the program of a package: only a safe file named like the package in a bin folder.
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::rpm::launchable::find;

fn tasks() -> PackageName {
    PackageName::parse("fs-tasks").expect("a package name")
}

/// A bin folder with `fs-tasks` of the given mode, and the list of files `rpm -ql` would print.
fn bin_with(mode: u32) -> (tempfile::TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fs-tasks");
    fs::write(&file, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    let listed = vec![file, PathBuf::from("/usr/share/doc/x")];
    (dir, listed)
}

fn me(dir: &tempfile::TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

#[test]
fn a_safe_file_named_like_the_package_is_its_launch() {
    let (dir, listed) = bin_with(0o755);
    let found = find(&tasks(), &listed, &[dir.path()], me(&dir));
    assert_eq!(found.unwrap().path(), dir.path().join("fs-tasks"));
}

#[test]
fn a_file_the_package_does_not_list_or_that_is_not_there_is_nothing() {
    let (dir, _) = bin_with(0o755);
    assert!(find(&tasks(), &[], &[dir.path()], me(&dir)).is_none());
    let listed = vec![dir.path().join("fs-other")];
    assert!(find(&tasks(), &listed, &[dir.path()], me(&dir)).is_none());
}

#[test]
fn a_file_others_can_write_or_that_nobody_can_run_is_not_started() {
    for mode in [0o775, 0o757, 0o666, 0o644] {
        let (dir, listed) = bin_with(mode);
        assert!(
            find(&tasks(), &listed, &[dir.path()], me(&dir)).is_none(),
            "{mode:o}"
        );
    }
}

#[test]
fn a_file_of_another_owner_is_not_started() {
    let (dir, listed) = bin_with(0o755);
    let other = me(&dir) + 1;
    assert!(find(&tasks(), &listed, &[dir.path()], other).is_none());
}

#[test]
fn a_link_is_not_started_even_when_it_leads_to_a_safe_file() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::write(&real, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o755)).unwrap();
    let link = dir.path().join("fs-tasks");
    symlink(&real, &link).unwrap();
    let owner = fs::metadata(dir.path()).unwrap().uid();
    assert!(find(&tasks(), &[link], &[dir.path()], owner).is_none());
}
