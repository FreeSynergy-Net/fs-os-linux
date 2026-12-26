//! Pattern: Test Double - a refused archive leaves no half-installed tree: the files written before the refused entry are gone again, no
//! list, no ledger fact and no link of the refused version is left, and the version that was active stays as it was.
#![cfg(unix)] // symbolic links of Unix: Windows port open

use std::fs;

use fs_module_packages_system::Version;

use super::ManifestStore;
use super::test_kit::{active, bytes, names, put, raw_tar, root_in};

const V1: Version = Version::new(1, 0, 0);
const V2: Version = Version::new(1, 1, 0);

/// An archive whose files are written before an entry that is refused.
fn refused_after_files() -> Vec<u8> {
    raw_tar(&[
        ("bin/first", tar::EntryType::Regular, "", b"one"),
        ("share/second", tar::EntryType::Regular, "", b"two"),
        ("bin/link", tar::EntryType::Symlink, "first", b""),
    ])
}

#[test]
fn a_refused_first_install_leaves_no_tree_no_list_and_no_link() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let told = put(&root, "tasks", V1, &refused_after_files()).unwrap_err();
    assert!(told.contains("link or special entry"), "{told}");
    assert_eq!(
        names(&root.join("packages/tasks")),
        Vec::<String>::new(),
        "no version folder and no folder beside it"
    );
    assert!(fs::symlink_metadata(root.join("current/tasks")).is_err());
    assert_eq!(ManifestStore::new(&root).names().unwrap().len(), 0);
    assert!(!root.join("replaced/tasks").exists());
}

#[test]
fn a_refused_update_leaves_the_active_version_with_its_list() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    let list = ManifestStore::new(&root).load("tasks").unwrap();
    assert!(put(&root, "tasks", V2, &refused_after_files()).is_err());
    assert_eq!(names(&root.join("packages/tasks")), ["1.0.0"]);
    assert_eq!(active(&root), "v1");
    assert_eq!(ManifestStore::new(&root).load("tasks").unwrap(), list);
}
