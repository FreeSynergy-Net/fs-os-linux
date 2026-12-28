//! Pattern: Test Double - what the kind says about an installed package: the answers of the record (files, origin, launch), and no kept version before a
//! second install. Moved with the facts from the own-files kind of the module repo. Written with AI help (Claude Sonnet 5.5).

use fs_core_os::{Origin, PackageSystem};
use fs_core_value::Version;

use crate::packages::tar_gz::object::TarGz;
use crate::packages::tar_gz::test_kit::{Idle, bytes, name, put};

fn kind(root: &std::path::Path) -> TarGz {
    TarGz::new(root, Box::new(Idle))
}

#[test]
fn the_files_the_origin_and_the_launch_are_answered_from_the_record() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root");
    put(&root, "tasks", Version::new(1, 0, 0), &bytes("v1")).unwrap();
    let object = kind(&root);
    let tasks = name("tasks");
    assert_ne!(object.origin(&tasks).unwrap(), Origin::Unknown);
    assert!(object.launchable(&tasks).unwrap().is_some());
    assert_eq!(object.files(&tasks).unwrap().paths().len(), 1);
    assert_eq!(object.kept(&tasks).unwrap(), Vec::<Version>::new());
}

#[test]
fn nothing_installed_has_no_files_no_origin_and_no_program() {
    let tmp = tempfile::tempdir().unwrap();
    let object = kind(&tmp.path().join("root"));
    let tasks = name("tasks");
    assert!(object.files(&tasks).is_err());
    assert_eq!(object.origin(&tasks).unwrap(), Origin::Unknown);
    assert_eq!(object.launchable(&tasks).unwrap(), None);
}
