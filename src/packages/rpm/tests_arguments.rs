//! Pattern: Test Double - no package name and no path is ever read as an option: a name that looks like one (`-qa`) is refused by
//! its type, and a crafted name or path that passes the type comes after `--` in EVERY call of `rpm` and `rpmkeys`.
use std::path::Path;

use fs_core_os::{PackageSystem, RepoId};
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::rpm::Capability;
use crate::packages::rpm::test_kit::Bench;
use crate::packages::rpm::test_stage::{order, staged};

/// A name the type takes that would still hurt as an option word: it must only ever appear behind `--`.
const CRAFTED: &str = "qa--all";

/// `--` comes before `word` in `args`, and `word` is there.
fn behind_the_end_of_options(args: &[String], word: &str) {
    let end = args.iter().position(|a| a == "--");
    let at = args.iter().rposition(|a| a == word);
    match (end, at) {
        (Some(end), Some(at)) => assert!(end < at, "{args:?}"),
        _ => panic!("no `--` before {word}: {args:?}"),
    }
}

#[test]
fn a_name_like_an_option_is_refused_by_every_type() {
    for bad in ["-qa", "--all", "-y"] {
        assert!(PackageName::parse(bad).is_err(), "{bad}");
        assert!(Capability::parse(bad).is_none(), "{bad}");
        assert_eq!(RepoId::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_crafted_name_comes_after_the_end_of_options_in_every_question_of_rpm() {
    let bench = Bench::new();
    let crafted = PackageName::parse(CRAFTED).expect("the type takes it");
    bench.set(|s| {
        s.installed.insert(CRAFTED.into(), "1.0.0".into());
        s.listing = (0, "/usr/bin/qa--all\n".into());
    });
    let rpm = bench.rpm();
    let _ = rpm.state(&crafted);
    let _ = rpm.files_of(&crafted);
    let _ = rpm.origins(&[&crafted]);
    let _ = rpm.facts(std::slice::from_ref(&crafted));
    let calls = bench.calls();
    assert!(calls.len() >= 4, "{}", calls.len());
    for call in calls.iter().filter(|c| c.program == "/usr/bin/rpm") {
        behind_the_end_of_options(&call.args, CRAFTED);
    }
}

#[test]
fn a_crafted_path_comes_after_the_end_of_options() {
    let bench = Bench::new();
    let _ = bench.rpm().owner_of(Path::new("-qa"));
    let calls = bench.calls();
    assert_eq!(calls.len(), 1);
    let args = &calls[0].args;
    assert_eq!(args[args.len() - 2], "--", "{args:?}");
    assert!(args[args.len() - 1].ends_with("/-qa"), "{args:?}");
}

#[test]
fn the_files_of_a_question_come_after_the_end_of_options() {
    let bench = Bench::new();
    let bytes = staged("tasks|1.0.0");
    let _ = bench.rpm().requirements_of(&bytes);
    let _ = bench.rpm().provides_of(&bytes);
    let tasks = PackageName::parse("tasks").expect("a name");
    assert!(bench.native.place(&order(&tasks, &bytes)).is_ok());
    let asked: Vec<_> = bench
        .calls()
        .into_iter()
        .filter(|c| c.args[0] == "-qp")
        .collect();
    assert_eq!(asked.len(), 3);
    for call in &asked {
        let last = call.args.last().expect("a file");
        behind_the_end_of_options(&call.args, last);
    }
}

#[test]
fn a_crafted_name_is_a_typed_field_of_the_remove_step_never_a_word() {
    let bench = Bench::new();
    let crafted = PackageName::parse(CRAFTED).expect("the type takes it");
    bench.set(|s| {
        s.installed.insert(CRAFTED.into(), "1.0.0".into());
    });
    let step = bench.native.remove(&crafted).expect("a step");
    assert_eq!(
        step,
        fs_core_os::PlanStep::Remove {
            system: fs_core_os::PlanSystem::Rpm,
            name: crafted
        }
    );
}

#[test]
fn a_capability_comes_after_the_end_of_options_in_both_questions() {
    let bench = Bench::new();
    let crafted = Capability::parse("qa--all()(64bit)").expect("the type takes it");
    let _ = bench.rpm().versions_of(&crafted);
    let _ = bench.rpm().provision_of(&crafted);
    let calls = bench.calls();
    assert_eq!(calls.len(), 2);
    for call in &calls {
        assert!(
            call.args.iter().any(|a| a == "--whatprovides"),
            "{:?}",
            call.args
        );
        assert_eq!(call.args[call.args.len() - 2], "--", "{:?}", call.args);
        behind_the_end_of_options(&call.args, crafted.as_str());
    }
}
