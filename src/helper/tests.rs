//! Rows of the install helper. They run as a plain person: the person's own user id stands in for root, the folders are the test's own.
//!
//! Pattern: Table of rows (check, ledger, copy and command rows).

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;
use std::time::Duration;

use fs_core_os::{InstallPlan, PlanId, PlanNonce, StagedName};
use fs_core_time::{BootId, Ticks};
use fs_core_value::Digest;
use sha2::{Digest as _, Sha256};

use super::{Ledger, Reason, check_plan, command_for, copy_staged};

pub(super) fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

pub(super) fn private_folder(root: &Path, name: &str) -> std::path::PathBuf {
    let path = root.join(name);
    std::fs::create_dir(&path).expect("a folder");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("mode");
    path
}

pub(super) fn digest_of(bytes: &[u8]) -> Digest {
    Digest::from_bytes(Sha256::digest(bytes).into())
}

pub(super) fn plan_text(expires: u64, step: &str) -> String {
    format!(
        "format = \"fs-install-plan/2\"\nnonce = \"000102030405060708090a0b0c0d0e0f\"\nuser = \"unix:{USER}\"\nboot = \"boot1\"\nexpires = {expires}\n\n[[step]]\n{step}",
        USER = me()
    )
}

pub(super) const REMOVE: &str = "kind = \"remove\"\nsystem = \"rpm\"\nname = \"nano\"\n";

/// The name a staged file has: the digest of its bytes and `.rpm`, nothing else.
pub(super) fn staged_name(digest: &Digest) -> String {
    format!("{digest}.rpm")
}

pub(super) fn install_step(digest: &Digest, staged: &str) -> String {
    format!(
        "kind = \"install\"\nsystem = \"rpm\"\nname = \"htop\"\nversion = \"3.3.0\"\ndigest = \"{digest}\"\nsize = 13\nstaged = \"{staged}\"\n"
    )
}

#[test]
fn a_plan_of_other_bytes_another_boot_or_a_past_time_is_refused() {
    let text = plan_text(600, REMOVE);
    let plan = InstallPlan::parse(text.as_bytes()).expect("a plan");
    let id = PlanId::of_plan(text.as_bytes());
    let boot = BootId::parse("boot1").expect("boot");
    let now = Ticks::since_boot(Duration::from_secs(10));
    assert_eq!(check_plan(&plan, text.as_bytes(), &id, &boot, now), Ok(()));
    let other = format!("{text} ");
    assert_eq!(
        check_plan(&plan, other.as_bytes(), &id, &boot, now),
        Err(Reason::IdDiffers)
    );
    let boot2 = BootId::parse("boot2").expect("boot");
    assert_eq!(
        check_plan(&plan, text.as_bytes(), &id, &boot2, now),
        Err(Reason::OtherBoot)
    );
    let late = Ticks::since_boot(Duration::from_secs(600));
    assert_eq!(
        check_plan(&plan, text.as_bytes(), &id, &boot, late),
        Err(Reason::Expired)
    );
}

#[test]
fn a_nonce_is_claimed_once_even_by_a_second_helper_and_a_swept_entry_frees_nothing_that_is_still_valid()
 {
    let scratch = tempfile::tempdir().expect("scratch");
    let folder = private_folder(scratch.path(), "ledger");
    let nonce = PlanNonce::from_bytes([7; 16]);
    Ledger::open(&folder, me())
        .expect("ledger")
        .claim(&nonce, 600, 10)
        .expect("first claim");
    // a new helper process opens the same folder: the replay is still refused, whatever state the person deleted
    assert_eq!(
        Ledger::open(&folder, me())
            .expect("ledger")
            .claim(&nonce, 600, 11),
        Err(Reason::Replayed)
    );
    // another plan is a free claim
    let other = PlanNonce::from_bytes([8; 16]);
    Ledger::open(&folder, me())
        .expect("ledger")
        .claim(&other, 900, 12)
        .expect("other claim");
    // after the first plan expired its entry is swept; the second stays
    let third = PlanNonce::from_bytes([9; 16]);
    Ledger::open(&folder, me())
        .expect("ledger")
        .claim(&third, 2000, 700)
        .expect("third claim");
    assert!(!folder.join(nonce.to_hex()).exists());
    assert!(folder.join(other.to_hex()).exists());
}

#[test]
fn a_ledger_folder_of_another_owner_or_open_to_others_is_refused() {
    let scratch = tempfile::tempdir().expect("scratch");
    let folder = private_folder(scratch.path(), "ledger");
    assert_eq!(
        Ledger::open(&folder, me().wrapping_add(1)).err(),
        Some(Reason::FolderNotPrivate)
    );
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o750)).expect("mode");
    assert_eq!(
        Ledger::open(&folder, me()).err(),
        Some(Reason::FolderNotPrivate)
    );
    let link = scratch.path().join("link");
    symlink(&folder, &link).expect("link");
    assert_eq!(
        Ledger::open(&link, me()).err(),
        Some(Reason::FolderNotPrivate)
    );
}

fn staged(scratch: &Path, bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf, StagedName) {
    let staging = private_folder(scratch, "staging");
    let into = private_folder(scratch, "root");
    std::fs::write(staging.join("htop.rpm"), bytes).expect("staged");
    (staging, into, StagedName::parse("htop.rpm").expect("name"))
}

#[test]
fn the_staged_file_is_copied_and_the_copy_is_what_the_tool_gets() {
    let scratch = tempfile::tempdir().expect("scratch");
    let (staging, into, name) = staged(scratch.path(), b"package bytes");
    let digest = digest_of(b"package bytes");
    let copy = copy_staged(&staging, &name, &digest, 13, me(), &into, me()).expect("copy");
    assert!(copy.path().starts_with(&into));
    // the person swaps the staged file after the check: the copy does not change
    std::fs::write(staging.join("htop.rpm"), b"evil bytes").expect("swap");
    assert_eq!(std::fs::read(copy.path()).expect("copy"), b"package bytes");
}

#[test]
fn another_digest_leaves_no_copy_behind() {
    let scratch = tempfile::tempdir().expect("scratch");
    let (staging, into, name) = staged(scratch.path(), b"package bytes");
    let wrong = digest_of(b"other bytes");
    assert_eq!(
        copy_staged(&staging, &name, &wrong, 13, me(), &into, me()).err(),
        Some(Reason::DigestDiffers)
    );
    assert_eq!(std::fs::read_dir(&into).expect("folder").count(), 0);
}

#[test]
fn a_staged_link_a_second_hard_link_and_a_folder_open_to_others_are_refused() {
    let scratch = tempfile::tempdir().expect("scratch");
    let (staging, into, name) = staged(scratch.path(), b"package bytes");
    let digest = digest_of(b"package bytes");
    std::fs::remove_file(staging.join("htop.rpm")).expect("remove");
    symlink("/etc/hostname", staging.join("htop.rpm")).expect("link");
    assert_eq!(
        copy_staged(&staging, &name, &digest, 13, me(), &into, me()).err(),
        Some(Reason::StagedNotOk)
    );
    std::fs::remove_file(staging.join("htop.rpm")).expect("remove");
    std::fs::write(scratch.path().join("elsewhere"), b"package bytes").expect("file");
    std::fs::hard_link(scratch.path().join("elsewhere"), staging.join("htop.rpm"))
        .expect("hard link");
    assert_eq!(
        copy_staged(&staging, &name, &digest, 13, me(), &into, me()).err(),
        Some(Reason::StagedNotOk)
    );
    std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755)).expect("mode");
    assert_eq!(
        copy_staged(&staging, &name, &digest, 13, me(), &into, me()).err(),
        Some(Reason::FolderNotPrivate)
    );
}

#[test]
fn the_command_of_a_step_is_built_from_compiled_words_and_the_copy() {
    let digest = digest_of(b"x");
    let install = InstallPlan::parse(plan_text(600, &install_step(&digest, "htop.rpm")).as_bytes())
        .expect("plan");
    let step = &install.steps()[0];
    let line = command_for(step, Some(Path::new("/var/lib/fs/copies/abc.rpm"))).expect("a line");
    let words: Vec<_> = line
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect();
    assert_eq!(words[0], "/usr/bin/dnf5");
    assert!(words.contains(&"--setopt=*.gpgcheck=1".to_owned()));
    assert!(words.contains(&"--setopt=localpkg_gpgcheck=1".to_owned()));
    // only what the plan names: no weak dependency, no repository
    assert!(words.contains(&"--setopt=install_weak_deps=False".to_owned()));
    assert!(words.contains(&"--disablerepo=*".to_owned()));
    assert_eq!(words[words.len() - 2], "--");
    assert_eq!(words[words.len() - 1], "/var/lib/fs/copies/abc.rpm");
    assert!(
        command_for(step, None).is_none(),
        "an install without its copy has no command"
    );
    assert!(
        command_for(step, Some(Path::new("relative.rpm"))).is_none(),
        "a relative path could read as an option"
    );
    let remove = InstallPlan::parse(plan_text(600, REMOVE).as_bytes()).expect("plan");
    let line = command_for(&remove.steps()[0], None).expect("a line");
    let words: Vec<_> = line
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect();
    // one named package only: `rpm -e` refuses when another package needs it and removes no dependent and no dependency
    assert_eq!(words, ["/usr/bin/rpm", "-e", "--", "nano"]);
}

#[test]
fn every_reason_gives_the_same_outward_answer() {
    let first = Reason::Replayed.outward();
    assert_eq!(
        first.to_string(),
        Reason::DigestDiffers.outward().to_string()
    );
    assert_eq!(first, Reason::Expired.outward());
}

#[test]
fn a_staged_file_of_another_size_than_the_plan_says_is_refused_and_leaves_no_copy() {
    let scratch = tempfile::tempdir().expect("scratch");
    let (staging, into, name) = staged(scratch.path(), b"package bytes");
    let digest = digest_of(b"package bytes");
    for wrong in [12, 14] {
        assert_eq!(
            copy_staged(&staging, &name, &digest, wrong, me(), &into, me()).err(),
            Some(Reason::StagedNotOk),
            "{wrong}"
        );
    }
    assert_eq!(std::fs::read_dir(&into).expect("folder").count(), 0);
}

#[test]
fn the_name_query_asks_the_header_of_the_copy_only() {
    use super::name_query_command;
    let line = name_query_command(Path::new("/var/lib/fs/copies/abc.rpm")).expect("a line");
    let words: Vec<_> = line
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        words,
        [
            "/usr/bin/rpm",
            "-qp",
            "--nomanifest",
            "--qf",
            "%{NAME}",
            "--",
            "/var/lib/fs/copies/abc.rpm"
        ]
    );
    assert!(name_query_command(Path::new("relative.rpm")).is_none());
}
