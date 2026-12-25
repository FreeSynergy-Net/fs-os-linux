//! Pattern: Test Double - the lines for `dpkg-deb` and `apt-get`: the file is asked and handed to `apt-get` through the privilege of the
//! host, a failing `apt-get` is told, and `apt-get` is elevated only as a proved system tool. The rules of the apply side are proven once
//! in `fs-kernel-os` over any package system; here is only what is the `deb` kind's own.
use std::path::Path;

use fs_kernel_os::{OsRefusalKind, PackageName};

use crate::packages::deb::object::APT;
use crate::packages::deb::test_kit::{Bench, name};
use crate::packages::deb::test_stage::{order, staged};

const HEAD: [&str; 4] = ["install", "-y", "--no-remove", "--"];

/// `Native::place` of `tasks` 1.0.0 over a file that holds `file`; the error is the detail of the refusal.
pub(crate) fn place(bench: &Bench, file: &str) -> Result<(), String> {
    let bytes = staged(file);
    let tasks = name();
    bench
        .native
        .place(&order(&tasks, &bytes), &*bench.root)
        .map_err(|r| r.detail().to_owned())
}

#[test]
fn the_files_of_a_transaction_are_one_run_as_root() {
    let bench = Bench::new();
    let names = ["tasks", "notes"].map(|n| PackageName::new(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let done = bench.native.place_together(&orders, &*bench.root);
    assert!(matches!(done, Some(Ok(()))), "{done:?}");
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].program, Path::new(APT));
    assert_eq!(runs[0].args[..4], HEAD);
    assert_eq!(runs[0].args.len(), 4 + 2);
    assert!(bench.clean());
}

#[test]
fn the_file_is_asked_and_handed_to_apt_as_the_one_elevated_command_and_removed_afterwards() {
    let bench = Bench::new();
    assert_eq!(place(&bench, "tasks|1.0.0"), Ok(()));
    let calls = bench.calls();
    let asked = calls
        .iter()
        .find(|c| c.program == "/usr/bin/dpkg-deb")
        .expect("the file was asked");
    assert_eq!(asked.args[..2], ["-f", "--"]);
    assert_eq!(asked.args[3..], ["Package", "Version"]);
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(run.program, Path::new(APT));
    assert_eq!(run.args[..4], HEAD);
    assert_eq!(run.args.len(), 5);
    let file = Path::new(&run.args[4]);
    assert!(file.is_absolute() && file.extension() == Some("deb".as_ref()));
    assert_eq!(asked.args[2], run.args[4]);
    assert_eq!(run.file.as_deref(), Some(&b"tasks|1.0.0"[..]));
    // the program of every start is a constant: nothing else ran as root
    assert!(calls.iter().all(|c| c.program != "/usr/bin/pkexec"));
    assert!(bench.clean());
}

#[test]
fn a_failing_apt_is_reported_and_leaves_no_file() {
    let bench = Bench::new();
    bench.set(|s| s.root = 126);
    assert_eq!(place(&bench, "tasks|1.0.0"), Err("apt-get failed".into()));
    assert!(bench.clean());
}

#[test]
fn apt_is_elevated_only_when_places_prove_it_a_system_tool() {
    // the real proof runs: the fake family has no real `/usr/bin/apt-get` file, so nothing is elevated and nothing is left
    let bench = Bench::built(|mut deb| {
        deb.made_up_tool = None;
        deb
    });
    let refused = place(&bench, "tasks|1.0.0");
    assert!(refused.is_err(), "{refused:?}");
    assert!(bench.as_root().is_empty() && bench.clean());
    let bytes = staged("tasks|1.0.0");
    let tasks = name();
    let refused = bench
        .native
        .place(&order(&tasks, &bytes), &*bench.root)
        .unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::Forbidden);
}

#[test]
fn removing_takes_the_line_for_apt() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
    });
    assert!(bench.native.remove(&name(), &*bench.root).is_ok());
    let runs = bench.as_root();
    assert_eq!(runs[0].program, Path::new(APT));
    assert_eq!(runs[0].args, ["remove", "-y", "--", "tasks"]);
}

#[test]
fn removing_what_is_not_there_never_reaches_apt() {
    let bench = Bench::new();
    let refused = bench.native.remove(&name(), &*bench.root).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
    assert!(bench.as_root().is_empty());
}

#[test]
fn a_prepared_file_is_removed_when_it_is_dropped() {
    use fs_kernel_os::kit::check_prepared_drop;
    let bench = Bench::new();
    let files = bench.tmp.path().join("files");
    let waiting = || std::fs::read_dir(&files).map_or(0, std::iter::Iterator::count);
    assert_eq!(
        check_prepared_drop(bench.deb(), &waiting, &name(), b"tasks|1.0.0"),
        Vec::<&str>::new()
    );
}
