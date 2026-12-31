//! Pattern: Test Double - the lines for `rpm` and the steps of a write: the file is asked, a file that is not what was asked never
//! becomes a step, an install is ONE typed install step of the staged bytes, a removal is ONE remove step, and no root command exists.
use std::path::Path;

use fs_core_os::{OsRefusalKind, PlanStep, PlanSystem};
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::rpm::test_kit::{Bench, name};
use crate::packages::rpm::test_stage::{order, staged};

/// `Native::place` of `tasks` 1.0.0 over a file that holds `file`; the error is the detail of the refusal.
fn place(bench: &Bench, file: &str) -> Result<Vec<PlanStep>, String> {
    let bytes = staged(file);
    let tasks = name();
    bench
        .native
        .place(&order(&tasks, &bytes))
        .map_err(|r| r.detail().to_owned())
}

#[test]
fn the_file_is_asked_and_becomes_one_install_step_of_the_staged_bytes_and_is_removed_afterwards() {
    let bench = Bench::new();
    let steps = place(&bench, "tasks|1.0.0").unwrap();
    let [
        PlanStep::Install {
            system,
            name: step_name,
            size,
            staged: file,
            ..
        },
    ] = steps.as_slice()
    else {
        panic!("one install step, got {steps:?}");
    };
    assert_eq!(*system, PlanSystem::Rpm);
    assert_eq!(step_name, &name());
    assert_eq!(*size, 11);
    assert!(file.as_str().ends_with(".rpm"));
    let calls = bench.calls();
    let asked = calls.iter().find(|c| c.args[0] == "-qp").unwrap();
    assert_eq!(asked.program, "/usr/bin/rpm");
    assert_eq!(
        asked.args[..4],
        ["-qp", "--nomanifest", "--qf", "%{NAME}|%{VERSION}\\n"]
    );
    assert_eq!(asked.args[4], "--");
    // the only programs started are the questions of rpm: no dnf, no pkexec
    assert!(calls.iter().all(|c| c.program == "/usr/bin/rpm"));
    assert!(bench.clean());
}

#[test]
fn a_file_that_does_not_hold_what_was_asked_never_becomes_a_step() {
    let bench = Bench::new();
    for file in ["other|1.0.0", "tasks|2.0.0"] {
        assert_eq!(place(&bench, file), Err("not-the-named-package".into()));
    }
    for said in [(0, ""), (0, "tasks|1.0.0\ntasks|1.0.0\n"), (0, "tasks\n")] {
        bench.set(|s| s.file = Some((said.0, said.1.into())));
        assert_eq!(
            place(&bench, "tasks|1.0.0"),
            Err("unreadable-package".into())
        );
    }
    bench.set(|s| s.file = Some((1, String::new())));
    assert_eq!(place(&bench, "tasks|1.0.0"), Err("rpm 1: boom".into()));
    assert!(bench.clean());
}

#[test]
fn removing_is_one_remove_step_of_the_name() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "26.11_6".into());
    });
    assert_eq!(
        bench.native.remove(&name()),
        Ok(PlanStep::Remove {
            system: PlanSystem::Rpm,
            name: name()
        })
    );
}

#[test]
fn removing_what_is_not_there_is_no_step() {
    let bench = Bench::new();
    let refused = bench.native.remove(&name()).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
}

#[test]
fn the_files_of_several_orders_are_several_install_steps_in_order() {
    let bench = Bench::new();
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let steps = bench.native.commit(&orders).unwrap();
    let got: Vec<_> = steps
        .iter()
        .map(|s| match s {
            PlanStep::Install { name, .. } => name.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(got, names);
    assert!(bench.clean());
}

#[test]
fn every_name_and_path_comes_after_the_end_of_the_options() {
    let bench = Bench::new();
    bench.set(|s| s.listing = (0, "/usr/bin/tasks\n".into()));
    bench.rpm().files_of(&name()).unwrap();
    let _ = bench.rpm().owner_of(Path::new("/usr/bin/tasks"));
    assert!(place(&bench, "tasks|1.0.0").is_ok());
    let mut seen = 0;
    for call in bench.calls() {
        if matches!(call.args[0].as_str(), "-ql" | "-qf" | "-qp") {
            let before_last = call.args.len() - 2;
            assert_eq!(call.args[before_last], "--", "{:?}", call.args);
            seen += 1;
        }
    }
    assert_eq!(seen, 3);
}
