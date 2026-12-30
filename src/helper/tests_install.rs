//! Rows of the installs of a plan: one transaction for all installs, a failing copy, a staged name that is not its digest, a header whose name
//! differs from the step, and a header that does not read.
//!
//! Pattern: Table of rows over the recording runner of `tests_run`.

use fs_core_os::PlanId;
use fs_core_value::{CheckedName as _, PackageName};

use super::tests::{REMOVE, digest_of, install_step, plan_text, rpm_bytes, staged_name};
use super::tests_run::{boot, now, ours, places, recording};
use super::{Installed, Reason, run_plan};

#[test]
fn the_installs_of_a_plan_are_one_transaction_and_a_remove_after_them_is_its_own_command() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    ours(&places, "nano");
    let mut steps = Vec::new();
    for name in ["fs-filesystem", "fs-module", "fs-program"] {
        // the header of each file names its own package, so the three copies have three digests
        let bytes = rpm_bytes(name);
        let digest = digest_of(&bytes);
        std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
        steps.push(
            install_step(&digest, &staged_name(&digest), bytes.len())
                .replace("\"htop\"", &format!("\"{name}\"")),
        );
    }
    steps.push(REMOVE.to_owned());
    let text = plan_text(600, &steps.join("\n[[step]]\n"));
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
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
        install_step(&one, &staged_name(&one), 13),
        install_step(&two, &staged_name(&two), 13).replace("\"htop\"", "\"other\""),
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
        let text = plan_text(600, &install_step(&digest, name, 13));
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
    let bytes = rpm_bytes("htop");
    let digest = digest_of(&bytes);
    std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
    let text = plan_text(
        600,
        &install_step(&digest, &staged_name(&digest), bytes.len()),
    );
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner).expect("a run");
}

#[test]
fn a_package_whose_header_names_another_package_is_refused_and_nothing_is_recorded() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    // the plan claims `htop`; the header of the file says it is `systemd`
    let bytes = rpm_bytes("systemd");
    let digest = digest_of(&bytes);
    std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
    let text = plan_text(
        600,
        &install_step(&digest, &staged_name(&digest), bytes.len()),
    );
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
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
fn a_file_whose_header_does_not_read_is_refused_before_anything_runs() {
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    // the bytes are the ones the plan names (digest and size agree), but they are not a package file
    let bytes = b"not a package".to_vec();
    let digest = digest_of(&bytes);
    std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
    let text = plan_text(
        600,
        &install_step(&digest, &staged_name(&digest), bytes.len()),
    );
    let id = PlanId::of_plan(text.as_bytes());
    let runner = recording(&places.ledger, true);
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::Io)
    );
    assert!(runner.lines.borrow().is_empty(), "no transaction ran");
}

/// A runner whose transaction succeeds and then takes the right to write away from the folder of installed names.
struct LocksTheLedger(std::path::PathBuf);

impl super::Runner for LocksTheLedger {
    fn run(&self, _line: &[std::ffi::OsString]) -> Result<bool, Reason> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o500)).expect("mode");
        Ok(true)
    }
}

#[test]
fn a_ledger_write_that_fails_after_the_transaction_is_its_own_reason() {
    use super::tests::me;
    if me() == 0 {
        return; // root writes into a folder of mode 0500; the row needs a person
    }
    let scratch = tempfile::tempdir().expect("scratch");
    let places = places(scratch.path());
    let bytes = rpm_bytes("htop");
    let digest = digest_of(&bytes);
    std::fs::write(places.staging.join(staged_name(&digest)), &bytes).expect("staged");
    let text = plan_text(
        600,
        &install_step(&digest, &staged_name(&digest), bytes.len()),
    );
    let id = PlanId::of_plan(text.as_bytes());
    let runner = LocksTheLedger(places.installed.clone());
    assert_eq!(
        run_plan(text.as_bytes(), &id, &boot(), now(), &places, &runner),
        Err(Reason::InstalledButNotRecorded)
    );
}
