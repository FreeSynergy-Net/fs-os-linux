//! Pattern: Test Double - the install, the update and the way back of the kind `tar-gz` through the rules of `Native`.
use std::fs;

use fs_core_os::{Order, OsRefusalKind, Presence};
use fs_core_value::Version;

use super::ManifestStore;
use super::test_kit::{
    Agrees, active, bytes, fingerprint, name, put, restore, root_in, staged, tar_gz,
};

const V1: Version = Version::new(1, 0, 0);
const V2: Version = Version::new(1, 1, 0);
const V3: Version = Version::new(1, 2, 0);
const NOT_REPLACED: &str = "version-not-kept";

#[test]
fn install_then_update_keeps_old_version_and_switches_current() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    assert_eq!(active(&root), "v1");
    put(&root, "tasks", V2, &bytes("v2")).unwrap();
    assert_eq!(active(&root), "v2");
    assert!(root.join("packages/tasks/1.0.0/bin/prog").exists());
}

#[test]
fn the_way_back_puts_the_previous_version_and_its_own_list_back() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    let first = ManifestStore::new(&root).load("tasks").unwrap().unwrap();
    // the signer of the fake stage: the fingerprint of every proof it hands out
    assert_eq!(first.signer, fingerprint().as_str());
    put(&root, "tasks", V2, &bytes("v2")).unwrap();
    assert_eq!(
        restore(&root, "tasks", Some(Version::new(9, 0, 0))),
        Err(NOT_REPLACED.into())
    );
    assert_eq!(active(&root), "v2");
    restore(&root, "tasks", Some(V1)).unwrap();
    assert_eq!(active(&root), "v1");
    assert_eq!(
        ManifestStore::new(&root).load("tasks").unwrap(),
        Some(first)
    );
}

#[test]
fn the_way_back_goes_only_to_what_was_replaced_and_only_once() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    for (v, text) in [(V1, "v1"), (V2, "v2"), (V3, "v3")] {
        put(&root, "tasks", v, &bytes(text)).unwrap();
    }
    // only the version the last switch replaced is kept for a way back
    assert_eq!(restore(&root, "tasks", Some(V1)), Err(NOT_REPLACED.into()));
    assert_eq!(active(&root), "v3");
    restore(&root, "tasks", Some(V2)).unwrap();
    assert_eq!(active(&root), "v2");
    // used up: no second step back
    assert_eq!(restore(&root, "tasks", Some(V1)), Err(NOT_REPLACED.into()));
    assert_eq!(active(&root), "v2");
}

#[test]
fn a_withdrawn_file_installs_nothing_and_leaves_the_link_where_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    let next = bytes("v2");
    let object = tar_gz(&root);
    let stage = staged(&next);
    stage.withdraw();
    let tasks = name("tasks");
    let r = object.place(&Order::new(&tasks, V2, &stage, ""), &Agrees);
    assert_eq!(r.unwrap_err().kind(), OsRefusalKind::Cancelled);
    assert_eq!(active(&root), "v1");
    assert_eq!(
        fs::read_dir(root.join("packages/tasks")).unwrap().count(),
        1
    );
}

#[test]
fn a_broken_archive_keeps_the_previous_version() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    assert!(put(&root, "tasks", V2, b"not a tarball").is_err());
    assert_eq!(active(&root), "v1");
    assert!(!root.join("packages/tasks/1.1.0").exists());
}

#[test]
fn failed_first_install_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    assert!(put(&root, "tasks", V1, b"nope").is_err());
    assert!(!root.join("current/tasks").exists());
    assert!(!root.join("packages/tasks/1.0.0").exists());
}

#[test]
fn a_wrapper_directory_named_after_the_package_is_stripped() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    for entry in ["tasks-1.0.0-linux/", "tasks-1.0.0-linux/tasks"] {
        let mut h = tar::Header::new_gnu();
        h.set_mode(0o755);
        if entry.ends_with('/') {
            h.set_entry_type(tar::EntryType::Directory);
            h.set_size(0);
            h.set_cksum();
            b.append_data(&mut h, entry, std::io::empty()).unwrap();
        } else {
            h.set_size(1);
            h.set_cksum();
            b.append_data(&mut h, entry, &b"x"[..]).unwrap();
        }
    }
    b.into_inner().unwrap().finish().unwrap();
    put(&root, "tasks", V1, &raw).unwrap();
    assert!(root.join("current/tasks/tasks").exists());
}

#[test]
fn reinstalling_the_same_version_with_a_broken_archive_keeps_the_working_install() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    // the version is already there: the archive is unpacked beside it to be compared; it cannot be read, so the install fails
    // and the working install is not touched, no temporary folder is left
    assert!(put(&root, "tasks", V1, b"nope").is_err());
    assert_eq!(
        fs::read_dir(root.join("packages/tasks")).unwrap().count(),
        1
    );
    assert_eq!(active(&root), "v1");
}

#[test]
fn a_relative_root_still_gives_working_links() {
    let tmp = tempfile::tempdir().unwrap();
    let link = tmp.path().join("root");
    // relative to the current directory of the test process
    let mut rel = std::path::PathBuf::new();
    for _ in std::env::current_dir().unwrap().components().skip(1) {
        rel.push("..");
    }
    rel.push(link.strip_prefix("/").unwrap());
    put(&rel, "tasks", V1, &bytes("v1")).unwrap();
    assert_eq!(active(&link), "v1");
}

#[test]
fn a_kept_version_that_changed_is_never_activated() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    put(&root, "tasks", V2, &bytes("v2")).unwrap();
    // someone changed the kept tree after it was proved and listed
    fs::write(root.join("packages/tasks/1.0.0/bin/prog"), "evil").unwrap();
    assert_eq!(
        restore(&root, "tasks", Some(V1)),
        Err("kept-version-changed".into())
    );
    assert_eq!(active(&root), "v2");
}

#[test]
fn a_damaged_ledger_refuses_and_never_guesses() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    put(&root, "tasks", V2, &bytes("v2")).unwrap();
    fs::write(root.join("replaced/tasks"), "../../etc").unwrap();
    let object = tar_gz(&root);
    let told = object.kept(&name("tasks")).unwrap_err();
    assert_eq!(told.kind(), OsRefusalKind::CannotProve);
    assert_eq!(
        restore(&root, "tasks", Some(V1)),
        Err("ledger-damaged".into())
    );
    assert_eq!(active(&root), "v2");
}

#[test]
fn k8_the_state_is_absent_or_present_with_its_version() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let object = tar_gz(&root);
    assert_eq!(object.state(&name("tasks")).unwrap(), Presence::Absent);
    put(&root, "tasks", V1, &bytes("v1")).unwrap();
    assert_eq!(
        object.state(&name("tasks")).unwrap(),
        Presence::present("1.0.0")
    );
}
