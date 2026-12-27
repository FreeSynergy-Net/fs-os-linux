//! Pattern: Test Double - a withdrawal at EVERY look leaves the system as it was (inside the crate: the looks can be counted only here).
#![cfg(unix)] // symbolic links of Unix: Windows port open

use std::cell::Cell;
use std::fs;

use fs_core_os::OsRefusalKind;
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};

use super::test_kit::{Idle, raw_tar};
use super::{ManifestStore, TarGz};

/// The bytes of an archive with one file for each of `files`, each file holding its own name.
fn bytes(files: &[&str]) -> Vec<u8> {
    let entries: Vec<_> = files
        .iter()
        .map(|file| (*file, tar::EntryType::Regular, "", file.as_bytes()))
        .collect();
    raw_tar(&entries)
}

#[test]
fn a_withdrawal_at_any_look_leaves_the_system_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let object = TarGz::new(tmp.path(), Box::new(Idle));
    let name = PackageName::parse("tasks").unwrap();
    let raw = bytes(&["a"]);
    object
        .unpack_and_switch(&name, &Version::new(1, 0, 0), "K", &raw, "s", &|| false)
        .unwrap();
    let list = ManifestStore::new(tmp.path()).load("tasks").unwrap();
    let fact = || fs::read_to_string(tmp.path().join("replaced/tasks")).unwrap();
    assert_eq!(fact(), "nothing");
    let raw = bytes(&["a", "b", "c"]);
    let mut stops = 0;
    loop {
        let looks = Cell::new(0);
        let stop = || {
            looks.set(looks.get() + 1);
            looks.get() > stops
        };
        let done = object.unpack_and_switch(&name, &Version::new(2, 0, 0), "K", &raw, "s", &stop);
        let Err(refused) = done else { break };
        assert_eq!(refused.kind(), OsRefusalKind::Cancelled, "look {stops}");
        let link = fs::read_link(tmp.path().join("current/tasks")).unwrap();
        assert!(link.ends_with("1.0.0"), "look {stops}");
        let versions = fs::read_dir(tmp.path().join("packages/tasks")).unwrap();
        assert_eq!(versions.count(), 1, "look {stops}");
        let now = ManifestStore::new(tmp.path()).load("tasks").unwrap();
        assert_eq!(now, list, "look {stops}");
        assert_eq!(fact(), "nothing", "look {stops}");
        stops += 1;
    }
    // start, the first pass of the reader (it asks at each of the three entries, it does not end early), the second pass (three entries),
    // before the rename, before the switch
    assert_eq!(stops, 9);
}
