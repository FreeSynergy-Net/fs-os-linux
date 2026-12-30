//! Rows of what root opens of a person's: the passwd home, the way below it, the plan files and the loader.
//!
//! Pattern: Table of rows (a link, a hard link, a FIFO, another owner, an oversize file, one row per refusal).

use std::ffi::OsStr;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;

use fs_core_os::PlanId;

use super::tests::{me, private_folder};
use super::{
    FolderPlanLoader, PlanLoader, Reason, Verify, open_person_folder, passwd_home, read_person_file,
};

fn made(root: &Path, parts: &[&str]) -> std::path::PathBuf {
    let mut path = root.to_path_buf();
    for part in parts {
        path = private_folder(&path, part);
    }
    path
}

#[test]
fn the_home_comes_from_the_first_passwd_entry_of_the_user_id() {
    let scratch = tempfile::tempdir().expect("scratch");
    let file = scratch.path().join("passwd");
    std::fs::write(&file, "root:x:0:0:r:/root:/bin/sh\nkal:x:1000:1000:K:/home/kal:/bin/sh\nother:x:1000:1000::/home/other:/bin/sh\n").expect("passwd");
    assert_eq!(passwd_home(&file, 1000), Ok("/home/kal".into()));
    assert_eq!(passwd_home(&file, 0), Ok("/root".into()));
    assert_eq!(passwd_home(&file, 77), Err(Reason::FolderNotPrivate));
    std::fs::write(&file, "kal:x:1000:1000:K:relative/home:/bin/sh\n").expect("passwd");
    assert_eq!(passwd_home(&file, 1000), Err(Reason::FolderNotPrivate));
}

#[test]
fn a_link_group_writable_or_foreign_folder_below_the_home_is_refused_but_the_home_may_be_a_link() {
    let scratch = tempfile::tempdir().expect("scratch");
    let home = made(scratch.path(), &["home"]);
    made(&home, &["a", "b"]);
    assert!(open_person_folder(&home, &["a", "b"], me()).is_ok());
    // the home itself may be a link
    let link_home = scratch.path().join("linkhome");
    symlink(&home, &link_home).expect("link");
    assert!(open_person_folder(&link_home, &["a", "b"], me()).is_ok());
    // a link at each level below it
    std::fs::remove_dir_all(home.join("a").join("b")).expect("remove");
    symlink(scratch.path(), home.join("a").join("b")).expect("link");
    assert_eq!(
        open_person_folder(&home, &["a", "b"], me()).err(),
        Some(Reason::FolderNotPrivate)
    );
    std::fs::remove_dir_all(home.join("a")).expect("remove");
    symlink(scratch.path(), home.join("a")).expect("link");
    assert_eq!(
        open_person_folder(&home, &["a", "b"], me()).err(),
        Some(Reason::FolderNotPrivate)
    );
    // another owner, and group/world-writable
    made(&home, &["c"]);
    assert_eq!(
        open_person_folder(&home, &["c"], me().wrapping_add(1)).err(),
        Some(Reason::FolderNotPrivate)
    );
    std::fs::set_permissions(home.join("c"), std::fs::Permissions::from_mode(0o770)).expect("mode");
    assert_eq!(
        open_person_folder(&home, &["c"], me()).err(),
        Some(Reason::FolderNotPrivate)
    );
    // no way up or sideways
    for bad in [[".."], ["a/b"], [""], ["."]] {
        assert_eq!(
            open_person_folder(&home, &bad, me()).err(),
            Some(Reason::FolderNotPrivate),
            "{bad:?}"
        );
    }
}

#[test]
fn a_person_file_is_a_regular_file_of_the_person_with_one_link_under_the_cap() {
    let scratch = tempfile::tempdir().expect("scratch");
    let folder_path = private_folder(scratch.path(), "f");
    let folder = open_person_folder(scratch.path(), &["f"], me()).expect("folder");
    std::fs::write(folder_path.join("ok"), b"hello").expect("file");
    assert_eq!(
        read_person_file(&folder, OsStr::new("ok"), me(), 16),
        Ok(b"hello".to_vec())
    );
    assert_eq!(
        read_person_file(&folder, OsStr::new("ok"), me().wrapping_add(1), 16),
        Err(Reason::StagedNotOk)
    );
    assert_eq!(
        read_person_file(&folder, OsStr::new("ok"), me(), 4),
        Err(Reason::StagedNotOk)
    );
    // a link, a hard link, a FIFO, a folder, a path
    symlink("/etc/hostname", folder_path.join("link")).expect("link");
    assert_eq!(
        read_person_file(&folder, OsStr::new("link"), me(), 99),
        Err(Reason::StagedNotOk)
    );
    std::fs::hard_link(folder_path.join("ok"), folder_path.join("twin")).expect("hard link");
    assert_eq!(
        read_person_file(&folder, OsStr::new("ok"), me(), 16),
        Err(Reason::StagedNotOk)
    );
    rustix::fs::mknodat(
        &folder,
        "fifo",
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .expect("fifo");
    assert_eq!(
        read_person_file(&folder, OsStr::new("fifo"), me(), 99),
        Err(Reason::StagedNotOk)
    );
    std::fs::create_dir(folder_path.join("dir")).expect("dir");
    assert_eq!(
        read_person_file(&folder, OsStr::new("dir"), me(), 99),
        Err(Reason::StagedNotOk)
    );
    assert_eq!(
        read_person_file(&folder, OsStr::new("a/b"), me(), 99),
        Err(Reason::StagedNotOk)
    );
}

/// Hands back the plan bytes only when the signature is the word `good`; sees the raw bytes, nothing parsed.
struct Judge;

impl Verify for Judge {
    fn verify(&self, _id: &PlanId, plan: &[u8], signature: &[u8]) -> Result<Vec<u8>, Reason> {
        if signature == b"good" {
            Ok(plan.to_vec())
        } else {
            Err(Reason::IdDiffers)
        }
    }
}

#[test]
fn the_plan_is_judged_as_raw_bytes_before_anything_reads_it() {
    let scratch = tempfile::tempdir().expect("scratch");
    let runtime = scratch.path().join("run");
    std::fs::create_dir(&runtime).expect("runtime");
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o755)).expect("mode");
    let plan_dir = made(&runtime, &[&me().to_string(), "fs-install"]);
    let id = PlanId::of_plan(b"junk that is no plan");
    std::fs::write(
        plan_dir.join(format!("{}.plan", id.to_hex())),
        b"junk that is no plan",
    )
    .expect("plan");
    std::fs::write(plan_dir.join(format!("{}.sig", id.to_hex())), b"bad").expect("signature");
    let loader = FolderPlanLoader::new(runtime.clone(), scratch.path().join("passwd"), Judge);
    // junk with a bad signature: the verifier's reason, never a parse reason
    assert_eq!(loader.load(&id, me()).err(), Some(Reason::IdDiffers));
    std::fs::write(plan_dir.join(format!("{}.sig", id.to_hex())), b"good").expect("signature");
    assert_eq!(
        loader.load(&id, me()).expect("verified").bytes,
        b"junk that is no plan"
    );
    // another person has no folder of that name that is theirs
    assert_eq!(
        loader.load(&id, me().wrapping_add(1)).err(),
        Some(Reason::FolderNotPrivate)
    );
    // the plan is consumed: its two files go, nothing else of the folder
    std::fs::write(plan_dir.join("other.plan"), b"another plan").expect("other");
    loader.consume(&id, me());
    assert!(!plan_dir.join(format!("{}.plan", id.to_hex())).exists());
    assert!(!plan_dir.join(format!("{}.sig", id.to_hex())).exists());
    assert!(plan_dir.join("other.plan").exists());
    // consuming again, or for another person, changes nothing and does not fail
    loader.consume(&id, me());
    loader.consume(&id, me().wrapping_add(1));
}
