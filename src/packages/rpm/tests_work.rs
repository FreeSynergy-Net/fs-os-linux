//! Pattern: Test Fixture - whether `rpm` is at work: its lock file is in the list of locks of the system. And the rows K11 and K14 of
//! the kit on this object (a lock is read, never guessed; a prepared file leaves nothing behind).
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fs_kernel_os::kit::{FakePackageSystem, FakePlaces, check_package_work, check_prepared_drop};
use fs_kernel_os::{PackageName, PackageSystem, PackageSystemName, PackageWork};
use fs_kernel_types::contract_name::CheckedName;
use fs_lib_system_program::fake::Fake;

use crate::packages::rpm::Rpm;
use crate::packages::rpm::test_kit::Bench;
use crate::packages::rpm::work::written;

/// An object that reads `locks` for the lock files `files`.
fn reading(locks: &Path, files: Vec<PathBuf>) -> Rpm {
    let fake = Fake::new(|_, _| unreachable!("looking at a lock starts no program"));
    Rpm::with_commander(
        Path::new("unused"),
        Arc::new(FakePlaces::standard()),
        Box::new(fake),
    )
    .locking(locks, files)
}

/// A folder with a lock file and a list of locks that says `held` of it (`true`: a process holds it).
fn world(held: bool) -> (tempfile::TempDir, Rpm) {
    let dir = tempfile::tempdir().unwrap();
    let lock = dir.path().join(".rpm.lock");
    fs::write(&lock, "").unwrap();
    let mine = written(&fs::metadata(&lock).unwrap());
    let other = "1: POSIX  ADVISORY  WRITE 10 00:26:6083359 0 EOF\n";
    let ours = format!("2: POSIX  ADVISORY  WRITE 4242 {mine} 0 EOF\n");
    let list = dir.path().join("locks");
    fs::write(
        &list,
        if held {
            format!("{other}{ours}")
        } else {
            other.to_owned()
        },
    )
    .unwrap();
    let rpm = reading(&list, vec![dir.path().join("not-there"), lock]);
    (dir, rpm)
}

#[test]
fn a_lock_that_is_held_is_busy_and_a_free_one_is_idle() {
    assert_eq!(world(true).1.at_work(), PackageWork::Busy);
    assert_eq!(world(false).1.at_work(), PackageWork::Idle);
    assert!(!world(true).1.at_work().settled());
    assert!(world(false).1.at_work().settled());
}

#[test]
fn a_list_or_a_lock_file_that_cannot_be_read_is_unknown() {
    let (dir, _) = world(false);
    let no_list = reading(
        &dir.path().join("no-list"),
        vec![dir.path().join(".rpm.lock")],
    );
    assert_eq!(no_list.at_work(), PackageWork::Unknown);
    let no_lock = reading(
        &dir.path().join("locks"),
        vec![dir.path().join("not-there")],
    );
    assert_eq!(no_lock.at_work(), PackageWork::Unknown);
}

#[test]
fn the_row_of_the_kit_holds_for_the_lock() {
    let (_a, idle) = world(false);
    let (_b, busy) = world(true);
    let (dir, _) = world(false);
    let unreadable = reading(&dir.path().join("no-list"), vec![]);
    let says_nothing = FakePackageSystem::new(PackageSystemName::parse("fake").unwrap(), &[]);
    let rows = check_package_work(&idle, &busy, &unreadable, &says_nothing);
    assert_eq!(rows, [] as [&str; 0]);
}

#[test]
fn the_row_of_the_kit_holds_for_a_prepared_file() {
    let bench = Bench::new();
    let folder = bench.tmp.path().join("files");
    let count = || fs::read_dir(&folder).map_or(0, Iterator::count);
    let tasks = PackageName::new("tasks").unwrap();
    let rows = check_prepared_drop(bench.rpm(), &count, &tasks, b"tasks|1.0.0");
    assert_eq!(rows, [] as [&str; 0]);
}

/// The real list of locks of this machine: a lock the test takes itself is read as busy, and idle again after it is let go.
#[test]
fn a_lock_taken_on_this_machine_is_seen_in_the_real_list() {
    if !Path::new("/proc/locks").exists() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let lock = dir.path().join(".rpm.lock");
    let file = fs::File::create(&lock).unwrap();
    let rpm = reading(Path::new("/proc/locks"), vec![lock]);
    assert_eq!(rpm.at_work(), PackageWork::Idle);
    file.lock().unwrap();
    assert_eq!(rpm.at_work(), PackageWork::Busy);
    file.unlock().unwrap();
    assert_eq!(rpm.at_work(), PackageWork::Idle);
}

/// The listing of a filesystem with anonymous devices names the lock `00:xx:inode` while `stat` reports another device: the lock must
/// still be seen (fail closed); a listed device that is not anonymous and differs, or another inode, is not the file.
#[test]
fn a_lock_on_an_anonymous_device_is_seen_by_its_inode() {
    let file = "00:39:4242";
    assert!(super::work::held_for_tests(
        "FLOCK ADVISORY WRITE 7 00:26:4242 0 EOF",
        file
    ));
    assert!(super::work::held_for_tests(
        "FLOCK ADVISORY WRITE 7 00:39:4242 0 EOF",
        file
    ));
    assert!(!super::work::held_for_tests(
        "FLOCK ADVISORY WRITE 7 00:26:4243 0 EOF",
        file
    ));
    assert!(!super::work::held_for_tests(
        "FLOCK ADVISORY WRITE 7 fd:01:4242 0 EOF",
        file
    ));
}
