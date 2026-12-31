//! Rows of the proof of a root-owned tool: a file and every folder above it, owned by the expected user and written by nobody else.
//!
//! Pattern: Table of rows over folders the test owns (the expected owner is the user of the test, the base is the test folder).

use std::cell::Cell;
use std::ffi::OsString;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};

use super::tests::me;
use super::{ProvenRunner, Reason, Runner, prove_root_tool};

fn tree() -> (tempfile::TempDir, PathBuf) {
    let base = tempfile::tempdir().expect("a folder");
    let bin = base.path().join("usr/bin");
    std::fs::create_dir_all(&bin).expect("folders");
    for dir in [base.path().join("usr"), bin.clone()] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).expect("mode");
    }
    let tool = bin.join("dnf5");
    std::fs::write(&tool, b"#!/bin/sh\n").expect("tool");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("mode");
    (base, tool)
}

fn base_of(dir: &tempfile::TempDir) -> &Path {
    dir.path()
}

#[test]
fn a_file_and_folders_of_the_owner_that_nobody_else_writes_are_proven() {
    let (dir, tool) = tree();
    assert_eq!(prove_root_tool(base_of(&dir), &tool, me()), Ok(()));
}

#[test]
fn a_file_of_another_owner_is_refused() {
    let (dir, tool) = tree();
    assert_eq!(
        prove_root_tool(base_of(&dir), &tool, me() + 1),
        Err(Reason::ToolNotRoot)
    );
}

#[test]
fn a_file_that_a_group_or_others_can_write_is_refused() {
    for mode in [0o775, 0o757] {
        let (dir, tool) = tree();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(mode)).expect("mode");
        assert_eq!(
            prove_root_tool(base_of(&dir), &tool, me()),
            Err(Reason::ToolNotRoot),
            "{mode:o}"
        );
    }
}

#[test]
fn a_folder_above_the_file_that_others_can_write_is_refused() {
    let (dir, tool) = tree();
    let bin = tool.parent().expect("bin").to_path_buf();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o777)).expect("mode");
    assert_eq!(
        prove_root_tool(base_of(&dir), &tool, me()),
        Err(Reason::ToolNotRoot)
    );
}

#[test]
fn a_link_as_the_file_or_as_a_folder_is_refused() {
    let (dir, tool) = tree();
    let link = tool.with_file_name("dnf");
    symlink(&tool, &link).expect("link");
    assert_eq!(
        prove_root_tool(base_of(&dir), &link, me()),
        Err(Reason::ToolNotRoot)
    );
    let folder_link = dir.path().join("lib");
    symlink(dir.path().join("usr"), &folder_link).expect("link");
    assert_eq!(
        prove_root_tool(base_of(&dir), &folder_link.join("bin/dnf5"), me()),
        Err(Reason::ToolNotRoot)
    );
}

#[test]
fn a_path_outside_the_base_a_climb_or_a_folder_is_refused() {
    let (dir, tool) = tree();
    let climb = dir.path().join("usr/../usr/bin/dnf5");
    for bad in [
        Path::new("/usr/bin/dnf5"),
        Path::new("dnf5"),
        climb.as_path(),
        dir.path().join("usr/bin").as_path(),
    ] {
        assert_eq!(
            prove_root_tool(base_of(&dir), bad, me()),
            Err(Reason::ToolNotRoot),
            "{bad:?}"
        );
    }
    assert_eq!(
        prove_root_tool(base_of(&dir), dir.path(), me()),
        Err(Reason::ToolNotRoot)
    );
    let _ = tool;
}

struct Counting {
    runs: Cell<u32>,
}

impl Runner for Counting {
    fn run(&self, _line: &[OsString]) -> Result<bool, Reason> {
        self.runs.set(self.runs.get() + 1);
        Ok(true)
    }
}

#[test]
fn a_command_of_an_unproven_program_is_never_started() {
    let (dir, tool) = tree();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o777)).expect("mode");
    let guard = ProvenRunner::new(Counting { runs: Cell::new(0) }, base_of(&dir), me());
    let line = [tool.into_os_string(), OsString::from("install")];
    assert_eq!(guard.run(&line), Err(Reason::ToolNotRoot));
    assert_eq!(guard.inner.runs.get(), 0);
}

#[test]
fn a_proven_program_is_started() {
    let (dir, tool) = tree();
    let guard = ProvenRunner::new(Counting { runs: Cell::new(0) }, base_of(&dir), me());
    let line = [tool.into_os_string()];
    assert_eq!(guard.run(&line), Ok(true));
    assert_eq!(guard.inner.runs.get(), 1);
}
