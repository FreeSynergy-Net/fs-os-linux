//! Pattern: Test Double - the answers of `state` on this object, the kit row for state answers, and every answer of `rpm` that must not be
//! read as "not installed".
use std::sync::Arc;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_lib_system_program::fake::Fake;
use fs_lib_system_program::{Ended, NotStarted};
use fs_os_contract::RootNode;
use fs_os_contract::kit::check_package_system;
use fs_os_contract::{PackageSystem, Presence};

use crate::packages::rpm::Rpm;
use crate::packages::rpm::test_kit::{Bench, name};

/// How a broken system answers, given the sentence it also wrote.
type Broken = fn(&str) -> Result<Ended, NotStarted>;

fn broken_rpm(answer: Broken) -> Rpm {
    let fake = Fake::new(move |_, _| answer("package tasks is not installed\n"));
    Rpm::with_commander(
        std::path::Path::new("unused"),
        Arc::new(RootNode),
        Box::new(fake),
    )
}

#[test]
fn the_row_of_the_contract_holds() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
    });
    let nothing = PackageName::parse("nothing").unwrap();
    let rows = check_package_system(
        bench.rpm(),
        &nothing,
        (&name(), "1.0.0"),
        &broken_rpm(|_| Err(NotStarted("/usr/bin/rpm: not there".into()))),
    );
    assert_eq!(rows, [] as [&str; 0]);
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn the_system_is_called_rpm() {
    assert_eq!(Bench::new().rpm().name().to_string(), "rpm");
}

#[test]
fn an_answer_that_names_no_single_version_is_never_installed_and_never_absent() {
    let bench = Bench::new();
    for (code, out) in [(0, "tasks|\n"), (0, "tasks|1.0.0\ntasks|2.0.0\n")] {
        bench.set(|s| s.query = Some((code, out.into())));
        assert_eq!(
            bench.rpm().state(&name()),
            Ok(Presence::Unknown),
            "{code} {out:?}"
        );
    }
    for (code, out) in [
        (0, "other|1.0.0\n"),
        (0, "tasks|1.0.0\nnoise\n"),
        (0, ""),
        // exit code 1 without the sentence of rpm, or about another name
        (1, ""),
        (1, "package other is not installed\n"),
        (2, ""),
    ] {
        bench.set(|s| s.query = Some((code, out.into())));
        let refused = bench.rpm().state(&name()).unwrap_err();
        assert_eq!(refused.detail(), "rpm: boom", "{code} {out:?}");
    }
    bench.set(|s| s.query = Some((0, "tasks|26.11_6\n".into())));
    assert_eq!(bench.rpm().state(&name()), Ok(Presence::present("26.11_6")));
    bench.set(|s| s.query = Some((1, "package tasks is not installed\n".into())));
    // the test commander writes "boom" to standard error: a warning, not an error
    assert_eq!(bench.rpm().state(&name()), Ok(Presence::Absent));
}

#[test]
fn a_reported_error_or_a_program_that_cannot_start_is_never_absent() {
    let broken: [Broken; 3] = [
        |out| {
            Ok(Ended::new(
                Some(1),
                out,
                "error: cannot open Packages database",
            ))
        },
        |out| Ok(Ended::new(None, out, "")),
        |_| Err(NotStarted("/usr/bin/rpm: not there".into())),
    ];
    for answer in broken {
        assert!(broken_rpm(answer).state(&name()).is_err());
    }
}

#[test]
fn the_system_says_what_is_installed_and_whose_a_file_is() {
    use std::path::Path;
    let bench = Bench::new();
    let says = |code, out: &str| bench.set(|s| s.query = Some((code, out.into())));
    says(0, "tasks|0.1.0~rc.6\n");
    assert_eq!(
        bench.rpm().installed_version(&name()),
        fs_core_value::Version::parse("0.1.0-rc.6").ok()
    );
    says(0, "tasks|1.0.0\ntasks|2.0.0\n");
    assert_eq!(bench.rpm().installed_version(&name()), None);
    says(0, "tasks 1.0.0-1\n");
    assert_eq!(
        bench.rpm().owner_of(Path::new("/usr/bin/tasks")),
        Some("tasks 1.0.0-1".into())
    );
    says(1, "");
    assert_eq!(bench.rpm().installed_version(&name()), None);
    assert_eq!(bench.rpm().owner_of(Path::new("/usr/bin/tasks")), None);
    assert_eq!(bench.as_root().len(), 0);
}

#[test]
fn several_names_are_answered_each_by_its_own_line_from_one_call() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
        s.installed.insert("notes".into(), "2.0.0".into());
    });
    let names = ["tasks", "gone", "notes"].map(|n| PackageName::parse(n).unwrap());
    let facts = bench.rpm().facts(&names);
    let states: Vec<_> = facts
        .iter()
        .map(|(n, f)| (n.as_str(), f.clone().map(|(s, _)| s)))
        .collect();
    assert_eq!(
        states,
        [
            ("tasks", Ok(Presence::present("1.0.0"))),
            ("gone", Ok(Presence::Absent)),
            ("notes", Ok(Presence::present("2.0.0"))),
        ]
    );
}
