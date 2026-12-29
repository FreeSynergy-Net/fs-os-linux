//! The rows ported from `fs-format-deb`: the lines for `dpkg` and `apt-get`, reading their answers, and the one elevated command.
//!
//! Pattern: Test Double - the rules of the apply side (the file is what was asked, it must have arrived, put back) are `Native`'s;
//! here is only what is the `deb` kind's own. The line of an elevated run now stands `--` before the first file or name (stricter than
//! the old kind, which had no marker).
use std::path::Path;

use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};
use fs_os_contract::{Order, OsRefusalKind, PackageSystem as _, Presence};

use crate::packages::deb::test_kit::{Bench, name};
use fs_os_contract::kit::staged;

const BEFORE_FILES: [&str; 4] = ["install", "-y", "--no-remove", "--"];

#[test]
fn the_files_of_a_transaction_are_one_run_as_root() {
    let bench = Bench::new();
    let (tasks, notes) = (name(), PackageName::parse("notes").unwrap());
    let (a, b) = (staged(b"tasks|1.0.0"), staged(b"notes|1.0.0"));
    let one = || Version::new(1, 0, 0);
    let orders = [
        Order::new(&tasks, one(), &a, ""),
        Order::new(&notes, one(), &b, ""),
    ];
    assert_eq!(
        bench.object.commit(&orders, bench.privilege()).unwrap(),
        "tasks=1.0.0 notes=1.0.0"
    );
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].program, "/usr/bin/apt-get");
    assert_eq!(runs[0].args[..4], BEFORE_FILES);
    assert_eq!(runs[0].args.len(), 4 + 2);
    assert!(bench.clean());
}

#[test]
fn the_file_is_asked_and_handed_to_apt_as_the_one_elevated_command_and_removed_afterwards() {
    let bench = Bench::new();
    assert_eq!(bench.place("tasks|1.0.0"), Ok(()));
    let calls = bench.calls();
    // the state is asked first, then the file (the order of the rules of `Native`)
    let asked = calls
        .iter()
        .find(|c| c.program == "/usr/bin/dpkg-deb")
        .expect("the file was asked");
    assert_eq!(asked.args[0], "-f");
    assert_eq!(asked.args[2..], ["Package", "Version"]);
    let run = &bench.as_root()[0];
    assert_eq!(run.program, "/usr/bin/apt-get");
    assert_eq!(run.args[..4], BEFORE_FILES);
    assert_eq!(run.args.len(), 5);
    let file = Path::new(&run.args[4]);
    assert!(file.is_absolute() && file.extension() == Some("deb".as_ref()));
    assert_eq!(asked.args[1], run.args[4]);
    assert_eq!(run.file.as_deref(), Some(&b"tasks|1.0.0"[..]));
    // the program of every start is a constant: nothing else ran as root
    assert!(calls.iter().all(|c| c.program != "/usr/bin/pkexec"));
    assert!(bench.clean());
}

#[test]
fn the_version_of_a_file_counts_without_epoch_and_revision() {
    for file in ["tasks|1.0.0-1", "tasks|2:1.0.0-0ubuntu3", "tasks|1:1.0.0"] {
        assert_eq!(Bench::new().place(file), Ok(()), "{file}");
    }
    let bench = Bench::new();
    let said = |out: &str| bench.set(|s| s.file = Some((0, out.into())));
    // the order of the control file, not of the question
    said("Version: 1.0.0-1\nPackage: other\n");
    assert_eq!(bench.place("x"), Err("not-the-named-package".into()));
    for file in ["tasks|2.0.0-1", "tasks|x:1.0.0", "tasks|1.0.0-rc.1-1"] {
        bench.set(|s| s.file = None);
        assert_eq!(
            bench.place(file),
            Err("not-the-named-package".into()),
            "{file}"
        );
    }
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_file_that_cannot_be_read_never_reaches_apt() {
    let bench = Bench::new();
    for out in [
        "",
        "Package: tasks\n",
        "Package: tasks\nVersion: 1.0.0\nVersion: 1.0.0\n",
        "Package: tasks\nVersion: 1.0.0\nDepends: x\n",
        "tasks\n1.0.0\n",
    ] {
        bench.set(|s| s.file = Some((0, out.into())));
        assert_eq!(bench.place("x"), Err("unreadable-package".into()), "{out}");
    }
    bench.set(|s| s.file = Some((2, String::new())));
    assert_eq!(bench.place("x"), Err("dpkg-deb 2: boom".into()));
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_failing_apt_is_reported_and_leaves_no_file() {
    let bench = Bench::new();
    bench.set(|s| s.root = 126);
    assert_eq!(bench.place("tasks|1.0.0"), Err("apt-get failed".into()));
    assert!(bench.clean());
}

#[test]
fn removing_takes_the_line_for_apt() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
    });
    bench.object.remove(&name(), bench.privilege()).unwrap();
    let run = &bench.as_root()[0];
    assert_eq!(run.program, "/usr/bin/apt-get");
    assert_eq!(run.args, ["remove", "-y", "--", "tasks"]);
}

#[test]
fn the_system_says_what_is_installed_and_whose_a_file_is() {
    let bench = Bench::new();
    let says = |code, out: &str| bench.set(|s| s.query = Some((code, out.into())));
    let deb = bench.object.system();
    says(0, "ii |0.1.0~rc.6\n");
    assert_eq!(
        deb.installed_version(&name()),
        Version::parse("0.1.0-rc.6").ok()
    );
    // removed, its configuration left behind: not installed
    says(0, "rc |1.0.0\n");
    let refused = bench.object.remove(&name(), bench.privilege()).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
    // half installed: there, with a version that does not count
    says(0, "iF |1.0.0\n");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.state(&name()).unwrap(), Presence::Unknown);
    says(2, "");
    let refused = bench.object.remove(&name(), bench.privilege()).unwrap_err();
    assert_eq!(refused.detail(), "dpkg-query: boom");
    says(0, "tasks: /usr/bin/tasks\n");
    assert_eq!(
        deb.owner_of(Path::new("/usr/bin/tasks")),
        Some("tasks: /usr/bin/tasks".into())
    );
    says(1, "");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.owner_of(Path::new("/usr/bin/tasks")), None);
    assert_eq!(bench.as_root().len(), 0);
}

/// The row `check_prepared_drop` of the old OS kit, written here (the system crate has no kit rows): a prepared file exists while
/// its value does and is gone when it is dropped, also after the value was read.
#[test]
fn k14_a_prepared_file_is_removed_when_it_is_dropped() {
    let bench = Bench::new();
    let deb = bench.object.system();
    let waiting = || std::fs::read_dir(&bench.files).map_or(0, std::iter::Iterator::count);
    assert_eq!(waiting(), 0);
    let file = deb.prepare(&name(), b"tasks|1.0.0").unwrap();
    assert_eq!(waiting(), 1);
    assert_eq!(file.holds().unwrap().0, name());
    assert!(file.operand().is_some());
    drop(file);
    assert_eq!(waiting(), 0);
}
