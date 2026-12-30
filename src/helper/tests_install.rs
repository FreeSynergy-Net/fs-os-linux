//! Rows of the installs of a plan: one transaction for all installs, a failing copy, a staged name that is not its digest, a header whose name
//! differs from the step, and the deadline of a query.
//!
//! Pattern: Table of rows over the recording runner of `tests_run`.

use std::ffi::OsString;
use std::time::Duration;

use fs_core_os::PlanId;
use fs_core_value::{CheckedName as _, PackageName};

use super::tests::{REMOVE, digest_of, install_step, plan_text, staged_name};
use super::tests_run::{boot, now, ours, places, recording};
use super::{Installed, Reason, Runner as _, run_plan};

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
