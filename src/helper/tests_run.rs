//! Rows of one run of a verified plan: the order, the copy and the failing step, with a recording runner.
//!
//! Pattern: Table of rows over a Test Double (the recording runner).

use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

use fs_core_os::PlanId;
use fs_core_time::{BootId, Ticks};

use super::tests::{REMOVE, digest_of, install_step, me, plan_text, private_folder, staged_name};
use super::{Installed, Reason};
use fs_core_value::{CheckedName as _, PackageName};
use std::ffi::OsString;

use crate::helper::{Places, Runner, run_plan};

/// Records every line it is asked to run; checks the order promised by `run_plan` through `watch`.
struct Recording {
    lines: RefCell<Vec<Vec<String>>>,
    ledger: std::path::PathBuf,
    claimed_at_run: RefCell<Vec<bool>>,
    outcome: bool,
    /// What the header of a copy says its name is, by the file stem of the copy (the digest); a copy not listed says `htop`.
    header_names: RefCell<std::collections::HashMap<String, String>>,
}

impl Runner for Recording {
    fn query(&self, line: &[OsString]) -> Result<Vec<u8>, Reason> {
        let copy = std::path::Path::new(line.last().expect("a copy"));
        let stem = copy
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let said = self.header_names.borrow().get(&stem).cloned();
        Ok(said.unwrap_or_else(|| "htop".to_owned()).into_bytes())
    }

    fn run(&self, line: &[OsString]) -> Result<bool, Reason> {
        self.lines.borrow_mut().push(
            line.iter()
                .map(|w| w.to_string_lossy().into_owned())
                .collect(),
        );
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
        header_names: RefCell::default(),
    }
}

fn places(scratch: &Path) -> Places {
    Places {
        ledger: private_folder(scratch, "ledger"),
        installed: private_folder(scratch, "installed"),
        copies: private_folder(scratch, "copies"),
        staging: private_folder(scratch, "staging"),
        person: me(),
        root: me(),
    }
}

fn ours(places: &Places, name: &str) {
    Installed::open(&places.installed, places.root)
        .expect("folder")
        .record(&PackageName::parse(name).expect("name"))
        .expect("record");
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
    ours(&places, "nano");
    let text = plan_text(600, REMOVE);
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
    assert_eq!(*runner.claimed_at_run.borrow(), [true]);
    assert_eq!(
        runner.lines.borrow()[0],
        ["/usr/bin/rpm", "-e", "--", "nano"]
    );
    // The remove forgot the name; it is recorded again so the replay is judged by the nonce, not by the ledger of names.
    ours(&places, "nano");
    let again = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &again),
        Err(Reason::Replayed)
    );
    assert!(again.lines.borrow().is_empty());
}

#[test]
fn an_install_hands_the_tool_the_copy_and_removes_it_after() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let digest = digest_of(b"package bytes");
    std::fs::write(places.staging.join(staged_name(&digest)), b"package bytes").expect("staged");
    let text = plan_text(600, &install_step(&digest, &staged_name(&digest)));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
    let line = runner.lines.borrow()[0].clone();
    let last = line.last().expect("a path");
    assert!(
        last.starts_with(places.copies.to_str().expect("text")),
        "{last}"
    );
    assert!(!last.starts_with(places.staging.to_str().expect("text")));
    assert_eq!(
        std::fs::read_dir(&places.copies).expect("folder").count(),
        0
    );
    assert!(
        !places.staging.join(staged_name(&digest)).exists(),
        "the staged file is consumed with its plan"
    );
}

#[test]
fn a_failing_step_ends_the_run_and_a_wrong_id_runs_nothing() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    ours(&places, "nano");
    let text = plan_text(600, REMOVE);
    let id = PlanId::of_plan(text.as_bytes());
    let failing = recording(&places.ledger, false);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &failing),
        Err(Reason::StepFailed)
    );
    let other = PlanId::of_plan(b"another plan");
    let never = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &other, &boot(), now(), &places, &never),
        Err(Reason::IdDiffers)
    );
    assert!(never.lines.borrow().is_empty());
    assert_eq!(
        run_plan(b"not a plan", &id, &boot(), now(), &places, &never),
        Err(Reason::BadPlan)
    );
}

#[test]
fn a_plan_for_another_user_runs_nothing_and_claims_nothing() {
    let scratch = tempfile::tempdir().expect("scratch");
    let mut places = places(scratch.path());
    places.person = me().wrapping_add(1);
    let text = plan_text(600, REMOVE);
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::OtherUser)
    );
    assert!(runner.lines.borrow().is_empty());
    assert_eq!(
        std::fs::read_dir(&places.ledger).expect("ledger").count(),
        0
    );
}

#[test]
fn a_plan_for_root_is_refused_even_when_the_person_is_root() {
    let scratch = tempfile::tempdir().expect("scratch");
    let mut places = places(scratch.path());
    places.person = 0;
    let text = plan_text(600, REMOVE).replace(&format!("unix:{}", me()), "unix:0");
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::OtherUser)
    );
    assert!(runner.lines.borrow().is_empty());
}

#[test]
fn a_remove_of_a_package_no_plan_installed_is_refused_before_anything_is_claimed() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let text = plan_text(600, REMOVE);
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::NotOurs)
    );
    assert!(runner.lines.borrow().is_empty());
    assert_eq!(
        std::fs::read_dir(&places.ledger).expect("ledger").count(),
        0
    );
}

#[test]
fn an_install_makes_its_package_removable_and_a_remove_makes_it_not_ours_again() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let digest = digest_of(b"package bytes");
    std::fs::write(places.staging.join(staged_name(&digest)), b"package bytes").expect("staged");
    let install = plan_text(600, &install_step(&digest, &staged_name(&digest)));
    let id = PlanId::of_plan(install.as_bytes());
    let runner = recording(&places.ledger, true);
    run_plan(install.as_bytes(), &id, &boot(), now(), &places, &runner).expect("install");
    let htop = PackageName::parse("htop").expect("name");
    let installed = Installed::open(&places.installed, places.root).expect("folder");
    assert!(installed.contains(&htop));
    let remove =
        plan_text(600, &REMOVE.replace("nano", "htop")).replace("0001020304", "1111111111");
    let id = PlanId::of_plan(remove.as_bytes());
    run_plan(remove.as_bytes(), &id, &boot(), now(), &places, &runner).expect("remove");
    assert!(!installed.contains(&htop));
}

#[test]
fn the_installs_of_a_plan_are_one_transaction_and_a_remove_after_them_is_its_own_command() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    ours(&places, "nano");
    let mut steps = Vec::new();
    let mut header_names = std::collections::HashMap::new();
    for (index, name) in ["fs-filesystem", "fs-module", "fs-program"]
        .into_iter()
        .enumerate()
    {
        // 13 bytes each, so the size of the step fits, and different bytes, so the three copies have three names
        let bytes = format!("package byte{index}");
        let digest = digest_of(bytes.as_bytes());
        header_names.insert(digest.to_string(), name.to_owned());
        std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
        steps.push(
            install_step(&digest, &staged_name(&digest))
                .replace("\"htop\"", &format!("\"{name}\"")),
        );
    }
    steps.push(REMOVE.to_owned());
    let text = plan_text(600, &steps.join("\n[[step]]\n"));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    *runner.header_names.borrow_mut() = header_names;
    run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
    let lines = runner.lines.borrow();
    assert_eq!(lines.len(), 2, "one install transaction, one remove");
    let install = &lines[0];
    assert_eq!(&install[..2], ["/usr/bin/dnf5", "install"]);
    let after_marker = install
        .iter()
        .skip_while(|word| *word != "--")
        .skip(1)
        .count();
    assert_eq!(after_marker, 3, "all three copies in the one command");
    assert_eq!(lines[1], ["/usr/bin/rpm", "-e", "--", "nano"]);
    let installed = Installed::open(&places.installed, places.root).expect("folder");
    for name in ["fs-filesystem", "fs-module", "fs-program"] {
        assert!(installed.contains(&PackageName::parse(name).expect("name")));
    }
    assert!(!installed.contains(&PackageName::parse("nano").expect("name")));
    assert_eq!(
        std::fs::read_dir(&places.copies).expect("folder").count(),
        0
    );
}

#[test]
fn a_copy_that_fails_leaves_no_copy_and_runs_no_command() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let (one, two) = (digest_of(b"package byte1"), digest_of(b"package byte2"));
    std::fs::write(places.staging.join(staged_name(&one)), b"package byte1").expect("staged");
    // the second staged file is missing
    let steps = [
        install_step(&one, &staged_name(&one)),
        install_step(&two, &staged_name(&two)).replace("\"htop\"", "\"other\""),
    ];
    let text = plan_text(600, &steps.join("\n[[step]]\n"));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    assert!(run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).is_err());
    assert!(runner.lines.borrow().is_empty());
    assert_eq!(
        std::fs::read_dir(&places.copies).expect("folder").count(),
        0
    );
}

#[test]
fn a_staged_name_that_is_not_the_digest_of_its_bytes_is_refused_before_anything_runs() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let digest = digest_of(b"package bytes");
    for name in ["htop.rpm", "../x.rpm", "-x.rpm"] {
        std::fs::write(places.staging.join("htop.rpm"), b"package bytes").expect("staged");
        let text = plan_text(600, &install_step(&digest, name));
        let Ok(plan) = fs_core_os::InstallPlan::parse(text.as_bytes()) else {
            continue; // a name the plan parser itself refuses
        };
        let _ = plan;
        let id = PlanId::of_plan(text.as_bytes());
        let runner = recording(&places.ledger, true);
        assert_eq!(
            run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
            Err(Reason::BadPlan),
            "{name}"
        );
        assert!(runner.lines.borrow().is_empty());
    }
    // the right name is accepted
    std::fs::write(places.staging.join(staged_name(&digest)), b"package bytes").expect("staged");
    let text = plan_text(600, &install_step(&digest, &staged_name(&digest)));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
}

#[test]
fn a_package_whose_header_names_another_package_is_refused_and_nothing_is_recorded() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let digest = digest_of(b"package bytes");
    std::fs::write(places.staging.join(staged_name(&digest)), b"package bytes").expect("staged");
    // the plan claims `htop`; the header of the file says it is `systemd`
    let text = plan_text(600, &install_step(&digest, &staged_name(&digest)));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    runner
        .header_names
        .borrow_mut()
        .insert(digest.to_string(), "systemd".to_owned());
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::BadPlan)
    );
    assert!(runner.lines.borrow().is_empty(), "no transaction ran");
    let installed = Installed::open(&places.installed, places.root).expect("folder");
    assert!(!installed.contains(&PackageName::parse("htop").expect("name")));
    assert!(!installed.contains(&PackageName::parse("systemd").expect("name")));
    assert_eq!(
        std::fs::read_dir(&places.copies).expect("folder").count(),
        0
    );
}

#[test]
fn a_query_that_writes_too_much_or_runs_too_long_is_an_error_not_a_hang() {
    use super::ProcessRunner;
    let runner = ProcessRunner::new(Duration::from_secs(5));
    let line = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
    // a short answer comes back whole
    assert_eq!(
        runner
            .query(&line(&["/usr/bin/printf", "htop"]))
            .expect("an answer"),
        b"htop"
    );
    // a command that keeps writing is cut at the bound and ended by the broken pipe
    assert_eq!(
        runner.query(&line(&["/usr/bin/yes"])),
        Err(Reason::Io),
        "more than the bound"
    );
    // a failing command is an error
    assert_eq!(runner.query(&line(&["/usr/bin/false"])), Err(Reason::Io));
    // one that runs past the limit is killed
    let slow = ProcessRunner::new(Duration::from_millis(300));
    assert_eq!(
        slow.query(&line(&["/usr/bin/sleep", "30"])),
        Err(Reason::Io)
    );
}
