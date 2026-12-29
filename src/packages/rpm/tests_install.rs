//! Pattern: Test Double - the lines for `rpm` and `dnf`: the file is asked and handed to `dnf` through the privilege of the host, a
//! file that is not what was asked never reaches `dnf`, a failing `dnf` is told, and `dnf` is elevated only as a proved system tool.
use std::path::Path;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::OsRefusalKind;

use crate::packages::rpm::dnf::KEY_GUARDS;
use crate::packages::rpm::object::DNF;
use crate::packages::rpm::test_kit::{Bench, name};
use crate::packages::rpm::test_stage::{order, staged};

const HEAD: [&str; 3] = ["install", "-y", "--setopt=metadata_expire=never"];

/// `Native::place` of `tasks` 1.0.0 over a file that holds `file`; the error is the detail of the refusal.
fn place(bench: &Bench, file: &str) -> Result<(), String> {
    let bytes = staged(file);
    let tasks = name();
    bench
        .native
        .place(&order(&tasks, &bytes), &*bench.root)
        .map_err(|r| r.detail().to_owned())
}

#[test]
fn the_file_is_asked_and_handed_to_dnf_through_the_privilege_and_removed_afterwards() {
    let bench = Bench::new();
    assert_eq!(place(&bench, "tasks|1.0.0"), Ok(()));
    let calls = bench.calls();
    let asked = calls.iter().find(|c| c.args[0] == "-qp").unwrap();
    assert_eq!(asked.program, "/usr/bin/rpm");
    assert_eq!(
        asked.args[..4],
        ["-qp", "--nomanifest", "--qf", "%{NAME}|%{VERSION}\\n"]
    );
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(run.program, Path::new(DNF));
    assert_eq!(run.args[..3], HEAD);
    assert_eq!(run.args[3..6], KEY_GUARDS);
    assert_eq!(run.args[6], "--");
    assert_eq!(run.args.len(), 8);
    let file = Path::new(&run.args[7]);
    assert!(file.is_absolute() && file.extension() == Some("rpm".as_ref()));
    assert_eq!(asked.args[4], "--");
    assert_eq!(asked.args[5], run.args[7]);
    assert_eq!(run.file.as_deref(), Some(&b"tasks|1.0.0"[..]));
    assert!(bench.clean());
}

#[test]
fn a_file_that_does_not_hold_what_was_asked_never_reaches_dnf() {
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
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_failing_dnf_is_reported_and_leaves_no_file() {
    let bench = Bench::new();
    bench.set(|s| s.root = 126);
    assert_eq!(place(&bench, "tasks|1.0.0"), Err("dnf failed".into()));
    assert!(bench.clean());
}

#[test]
fn dnf_is_elevated_only_when_places_prove_it_a_system_tool() {
    // the real proof runs: `/usr/bin/dnf` is a link and on no list of the fake family, `/usr/bin/dnf5` is on no list of the fake
    // family either: nothing is elevated, nothing is left
    for tool in ["/usr/bin/dnf", DNF] {
        let bench = Bench::built(|rpm| rpm.at_tool(tool.into()));
        let bytes = staged("tasks|1.0.0");
        let tasks = name();
        let refused = bench
            .native
            .place(&order(&tasks, &bytes), &*bench.root)
            .unwrap_err();
        assert_eq!(refused.kind(), OsRefusalKind::Forbidden, "{tool}");
        assert!(bench.as_root().is_empty() && bench.clean());
    }
}

#[test]
fn removing_takes_the_line_for_dnf() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "26.11_6".into());
    });
    assert!(bench.native.remove(&name(), &*bench.root).is_ok());
    let runs = bench.as_root();
    assert_eq!(runs[0].program, Path::new(DNF));
    assert_eq!(runs[0].args, ["remove", "-y", "--", "tasks"]);
}

#[test]
fn removing_what_is_not_there_never_reaches_dnf() {
    let bench = Bench::new();
    let refused = bench.native.remove(&name(), &*bench.root).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
    assert!(bench.as_root().is_empty());
}

#[test]
fn the_files_of_several_orders_are_one_run_as_root() {
    let bench = Bench::new();
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let done = bench.native.place_together(&orders, &*bench.root);
    assert!(matches!(done, Some(Ok(()))), "{done:?}");
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].args[..3], HEAD);
    assert_eq!(runs[0].args[3..6], KEY_GUARDS);
    assert_eq!(runs[0].args[6], "--");
    assert_eq!(runs[0].args.len(), 7 + 2);
    assert!(bench.clean());
}

#[test]
fn every_name_and_path_comes_after_the_end_of_the_options() {
    let bench = Bench::new();
    bench.set(|s| s.listing = (0, "/usr/bin/tasks\n".into()));
    bench.rpm().files_of(&name()).unwrap();
    let _ = bench.rpm().owner_of(Path::new("/usr/bin/tasks"));
    assert_eq!(place(&bench, "tasks|1.0.0"), Ok(()));
    assert!(bench.native.remove(&name(), &*bench.root).is_ok());
    let mut seen = 0;
    for call in bench.calls() {
        if matches!(call.args[0].as_str(), "-ql" | "-qf" | "-qp") {
            let before_last = call.args.len() - 2;
            assert_eq!(call.args[before_last], "--", "{:?}", call.args);
            seen += 1;
        }
    }
    assert_eq!(seen, 3);
    let runs = bench.as_root();
    assert_eq!(runs.len(), 2);
    for run in runs {
        let at = run.args.iter().position(|a| a == "--").unwrap();
        assert_eq!(run.args.len(), at + 2, "{:?}", run.args);
    }
}

/// The default tool is on the closed list of this family and the real proof takes it where the system has it (`/usr/bin/dnf5`, a
/// root-owned file); the run is then built with the identity of the checked file.
#[cfg(feature = "places")]
#[test]
fn the_default_dnf_is_proved_by_the_places_of_linux_where_the_system_has_it() {
    assert!(crate::tools::elevatable().contains(&std::path::PathBuf::from(DNF)));
    if !Path::new(DNF).exists() {
        return;
    }
    let places = std::sync::Arc::new(crate::places::LinuxPlaces::new());
    let rpm =
        crate::packages::rpm::Rpm::sealed(Path::new("/nowhere"), places, &[]).expect("no ids");
    let run = rpm.elevated(vec![fs_os_contract::Argument::Flag("--version")]);
    let run = run.expect("the real dnf5 is a tool of the system");
    assert!(run.program().identity().is_some());
    assert_eq!(run.program().path(), Path::new(DNF));
}
