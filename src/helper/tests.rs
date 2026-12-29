//! Rows of the install helper. They run as a plain person: the person's own user id stands in for root, the folders are the test's own.

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;
use std::time::Duration;

use fs_core_os::{InstallPlan, PlanId, PlanNonce, StagedName};
use fs_core_time::{BootId, Ticks};
use fs_core_value::Digest;
use sha2::{Digest as _, Sha256};

use super::{Ledger, Reason, check_plan, command_for, copy_staged};

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn private_folder(root: &Path, name: &str) -> std::path::PathBuf {
    let path = root.join(name);
    std::fs::create_dir(&path).expect("a folder");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("mode");
    path
}

fn digest_of(bytes: &[u8]) -> Digest {
    Digest::from_bytes(Sha256::digest(bytes).into())
}

fn plan_text(expires: u64, step: &str) -> String {
    format!(
        "format = \"fs-install-plan/1\"\nnonce = \"000102030405060708090a0b0c0d0e0f\"\nboot = \"boot1\"\nexpires = {expires}\n\n[[step]]\n{step}"
    )
}

const REMOVE: &str = "kind = \"remove\"\nsystem = \"rpm\"\nname = \"nano\"\n";

fn install_step(digest: &Digest, staged: &str) -> String {
    format!(
        "kind = \"install\"\nsystem = \"rpm\"\nname = \"htop\"\nversion = \"3.3.0\"\ndigest = \"{digest}\"\nstaged = \"{staged}\"\n"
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
    assert_eq!(check_plan(&plan, other.as_bytes(), &id, &boot, now), Err(Reason::IdDiffers));
    let boot2 = BootId::parse("boot2").expect("boot");
    assert_eq!(check_plan(&plan, text.as_bytes(), &id, &boot2, now), Err(Reason::OtherBoot));
    let late = Ticks::since_boot(Duration::from_secs(600));
    assert_eq!(check_plan(&plan, text.as_bytes(), &id, &boot, late), Err(Reason::Expired));
}

#[test]
fn a_nonce_is_claimed_once_even_by_a_second_helper_and_a_swept_entry_frees_nothing_that_is_still_valid() {
    let scratch = tempfile::tempdir().expect("scratch");
    let folder = private_folder(scratch.path(), "ledger");
    let nonce = PlanNonce::from_bytes([7; 16]);
    Ledger::open(&folder, me()).expect("ledger").claim(&nonce, 600, 10).expect("first claim");
    // a new helper process opens the same folder: the replay is still refused, whatever state the person deleted
    assert_eq!(Ledger::open(&folder, me()).expect("ledger").claim(&nonce, 600, 11), Err(Reason::Replayed));
    // another plan is a free claim
    let other = PlanNonce::from_bytes([8; 16]);
    Ledger::open(&folder, me()).expect("ledger").claim(&other, 900, 12).expect("other claim");
    // after the first plan expired its entry is swept; the second stays
    let third = PlanNonce::from_bytes([9; 16]);
    Ledger::open(&folder, me()).expect("ledger").claim(&third, 2000, 700).expect("third claim");
    assert!(!folder.join(nonce.to_hex()).exists());
    assert!(folder.join(other.to_hex()).exists());
}

#[test]
fn a_ledger_folder_of_another_owner_or_open_to_others_is_refused() {
    let scratch = tempfile::tempdir().expect("scratch");
    let folder = private_folder(scratch.path(), "ledger");
    assert_eq!(Ledger::open(&folder, me().wrapping_add(1)).err(), Some(Reason::FolderNotPrivate));
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o750)).expect("mode");
    assert_eq!(Ledger::open(&folder, me()).err(), Some(Reason::FolderNotPrivate));
    let link = scratch.path().join("link");
    symlink(&folder, &link).expect("link");
    assert_eq!(Ledger::open(&link, me()).err(), Some(Reason::FolderNotPrivate));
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
    let copy = copy_staged(&staging, &name, &digest, me(), &into, me()).expect("copy");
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
    assert_eq!(copy_staged(&staging, &name, &wrong, me(), &into, me()).err(), Some(Reason::DigestDiffers));
    assert_eq!(std::fs::read_dir(&into).expect("folder").count(), 0);
}

#[test]
fn a_staged_link_a_second_hard_link_and_a_folder_open_to_others_are_refused() {
    let scratch = tempfile::tempdir().expect("scratch");
    let (staging, into, name) = staged(scratch.path(), b"package bytes");
    let digest = digest_of(b"package bytes");
    std::fs::remove_file(staging.join("htop.rpm")).expect("remove");
    symlink("/etc/hostname", staging.join("htop.rpm")).expect("link");
    assert_eq!(copy_staged(&staging, &name, &digest, me(), &into, me()).err(), Some(Reason::StagedNotOk));
    std::fs::remove_file(staging.join("htop.rpm")).expect("remove");
    std::fs::write(scratch.path().join("elsewhere"), b"package bytes").expect("file");
    std::fs::hard_link(scratch.path().join("elsewhere"), staging.join("htop.rpm")).expect("hard link");
    assert_eq!(copy_staged(&staging, &name, &digest, me(), &into, me()).err(), Some(Reason::StagedNotOk));
    std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755)).expect("mode");
    assert_eq!(copy_staged(&staging, &name, &digest, me(), &into, me()).err(), Some(Reason::FolderNotPrivate));
}

#[test]
fn the_command_of_a_step_is_built_from_compiled_words_and_the_copy() {
    let digest = digest_of(b"x");
    let install = InstallPlan::parse(plan_text(600, &install_step(&digest, "htop.rpm")).as_bytes()).expect("plan");
    let step = &install.steps()[0];
    let line = command_for(step, Some(Path::new("/var/lib/fs/copies/abc.rpm"))).expect("a line");
    let words: Vec<_> = line.iter().map(|w| w.to_string_lossy().into_owned()).collect();
    assert_eq!(words[0], "/usr/bin/dnf5");
    assert!(words.contains(&"--setopt=*.gpgcheck=1".to_owned()));
    assert!(words.contains(&"--setopt=localpkg_gpgcheck=1".to_owned()));
    assert_eq!(words[words.len() - 2], "--");
    assert_eq!(words[words.len() - 1], "/var/lib/fs/copies/abc.rpm");
    assert!(command_for(step, None).is_none(), "an install without its copy has no command");
    assert!(command_for(step, Some(Path::new("relative.rpm"))).is_none(), "a relative path could read as an option");
    let remove = InstallPlan::parse(plan_text(600, REMOVE).as_bytes()).expect("plan");
    let line = command_for(&remove.steps()[0], None).expect("a line");
    let words: Vec<_> = line.iter().map(|w| w.to_string_lossy().into_owned()).collect();
    assert_eq!(words, ["/usr/bin/dnf5", "remove", "-y", "--", "nano"]);
}

#[test]
fn every_reason_gives_the_same_outward_answer() {
    let first = Reason::Replayed.outward();
    assert_eq!(first.to_string(), Reason::DigestDiffers.outward().to_string());
    assert_eq!(first, Reason::Expired.outward());
}

mod run_rows {
    use std::cell::RefCell;
    use std::ffi::OsString;

    use super::*;
    use crate::helper::{Places, Runner, run_plan};

    /// Records every line it is asked to run; checks the order promised by `run_plan` through `watch`.
    struct Recording {
        lines: RefCell<Vec<Vec<String>>>,
        ledger: std::path::PathBuf,
        claimed_at_run: RefCell<Vec<bool>>,
        outcome: bool,
    }

    impl Runner for Recording {
        fn run(&self, line: &[OsString]) -> Result<bool, Reason> {
            self.lines.borrow_mut().push(line.iter().map(|w| w.to_string_lossy().into_owned()).collect());
            let claimed = std::fs::read_dir(&self.ledger).expect("ledger").count() > 0;
            self.claimed_at_run.borrow_mut().push(claimed);
            Ok(self.outcome)
        }
    }

    fn recording(ledger: &Path, outcome: bool) -> Recording {
        Recording {
            lines: RefCell::default(),
            ledger: ledger.to_path_buf(),
            claimed_at_run: RefCell::default(),
            outcome,
        }
    }

    fn places(scratch: &Path) -> Places {
        Places {
            ledger: private_folder(scratch, "ledger"),
            copies: private_folder(scratch, "copies"),
            staging: private_folder(scratch, "staging"),
            person: me(),
            root: me(),
        }
    }

    fn now() -> Ticks {
        Ticks::since_boot(Duration::from_secs(10))
    }

    fn boot() -> BootId {
        BootId::parse("boot1").expect("boot")
    }

    #[test]
    fn the_nonce_is_claimed_before_the_first_command_and_a_replay_runs_nothing() {
        let scratch = tempfile::tempdir().expect("scratch");
        let places = places(scratch.path());
        let text = plan_text(600, REMOVE);
        let id = PlanId::of_plan(text.as_bytes());
        let runner = recording(&places.ledger, true);
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
        assert_eq!(*runner.claimed_at_run.borrow(), [true]);
        assert_eq!(runner.lines.borrow()[0], ["/usr/bin/dnf5", "remove", "-y", "--", "nano"]);
        let again = recording(&places.ledger, true);
        assert_eq!(run_plan(text.as_bytes(), &id, &boot(), now(), &places, &again), Err(Reason::Replayed));
        assert!(again.lines.borrow().is_empty());
    }

    #[test]
    fn an_install_hands_the_tool_the_copy_and_removes_it_after() {
        let scratch = tempfile::tempdir().expect("scratch");
        let places = places(scratch.path());
        std::fs::write(places.staging.join("htop.rpm"), b"package bytes").expect("staged");
        let text = plan_text(600, &install_step(&digest_of(b"package bytes"), "htop.rpm"));
        let id = PlanId::of_plan(text.as_bytes());
        let runner = recording(&places.ledger, true);
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
        let line = runner.lines.borrow()[0].clone();
        let last = line.last().expect("a path");
        assert!(last.starts_with(places.copies.to_str().expect("text")), "{last}");
        assert!(!last.starts_with(places.staging.to_str().expect("text")));
        assert_eq!(std::fs::read_dir(&places.copies).expect("folder").count(), 0);
    }

    #[test]
    fn a_failing_step_ends_the_run_and_a_wrong_id_runs_nothing() {
        let scratch = tempfile::tempdir().expect("scratch");
        let places = places(scratch.path());
        let text = plan_text(600, REMOVE);
        let id = PlanId::of_plan(text.as_bytes());
        let failing = recording(&places.ledger, false);
        assert_eq!(run_plan(text.as_bytes(), &id, &boot(), now(), &places, &failing), Err(Reason::StepFailed));
        let other = PlanId::of_plan(b"another plan");
        let never = recording(&places.ledger, true);
        assert_eq!(run_plan(text.as_bytes(), &other, &boot(), now(), &places, &never), Err(Reason::IdDiffers));
        assert!(never.lines.borrow().is_empty());
        assert_eq!(run_plan(b"not a plan", &id, &boot(), now(), &places, &never), Err(Reason::BadPlan));
    }
}
