//! The rows ported from `fs-format-deb`: the lines for `dpkg`, reading their answers, and the refusal of every write step (a deb step is
//! not in the plan grammar of the first tag).
//!
//! Pattern: Test Double - the rules of the apply side (the file is what was asked, the way back) are `Native`'s; here is only what is
//! the `deb` kind's own.
use std::path::Path;

use fs_core_os::{Order, OsRefusalKind, PackageSystem as _, Presence};
use fs_core_value::CheckedName as _;
use fs_core_value::{PackageName, Version};

use crate::packages::deb::test_kit::{Bench, name};
use fs_core_os::kit::staged;

#[test]
fn no_install_step_of_a_deb_is_ever_built() {
    let bench = Bench::new();
    let told = bench.object.place(&Order::new(
        &name(),
        Version::new(1, 0, 0),
        &staged(b"tasks|1.0.0"),
        "",
    ));
    assert_eq!(told.unwrap_err().kind(), OsRefusalKind::Unsupported);
    let (tasks, notes) = (name(), PackageName::parse("notes").unwrap());
    let (a, b) = (staged(b"tasks|1.0.0"), staged(b"notes|1.0.0"));
    let one = || Version::new(1, 0, 0);
    let orders = [
        Order::new(&tasks, one(), &a, ""),
        Order::new(&notes, one(), &b, ""),
    ];
    assert_eq!(
        bench.object.commit(&orders).unwrap_err().kind(),
        OsRefusalKind::Unsupported
    );
    assert!(
        bench
            .calls()
            .iter()
            .all(|c| c.program != "/usr/bin/apt-get")
    );
    assert!(bench.clean());
}

#[test]
fn no_remove_step_of_a_deb_is_ever_built() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
    });
    let told = bench.object.remove(&name()).unwrap_err();
    assert_eq!(told.kind(), OsRefusalKind::Unsupported);
}

#[test]
fn the_version_of_a_file_counts_without_epoch_and_revision() {
    for file in ["tasks|1.0.0-1", "tasks|2:1.0.0-0ubuntu3", "tasks|1:1.0.0"] {
        assert_eq!(Bench::new().look(file), Ok(()), "{file}");
    }
    let bench = Bench::new();
    let said = |out: &str| bench.set(|s| s.file = Some((0, out.into())));
    // the order of the control file, not of the question
    said("Version: 1.0.0-1\nPackage: other\n");
    assert_eq!(bench.look("x"), Err("not-the-named-package".into()));
    for file in ["tasks|2.0.0-1", "tasks|x:1.0.0", "tasks|1.0.0-rc.1-1"] {
        bench.set(|s| s.file = None);
        assert_eq!(
            bench.look(file),
            Err("not-the-named-package".into()),
            "{file}"
        );
    }
    assert!(bench.clean());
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
        assert_eq!(bench.look("x"), Err("unreadable-package".into()), "{out}");
    }
    bench.set(|s| s.file = Some((2, String::new())));
    assert_eq!(bench.look("x"), Err("dpkg-deb 2: boom".into()));
    assert!(bench.clean());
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
    let refused = bench.object.remove(&name()).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
    // half installed: there, with a version that does not count
    says(0, "iF |1.0.0\n");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.state(&name()).unwrap(), Presence::Unknown);
    says(2, "");
    let refused = bench.object.remove(&name()).unwrap_err();
    assert_eq!(refused.detail(), "dpkg-query: boom");
    says(0, "tasks: /usr/bin/tasks\n");
    assert_eq!(
        deb.owner_of(Path::new("/usr/bin/tasks")),
        Some("tasks: /usr/bin/tasks".into())
    );
    says(1, "");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.owner_of(Path::new("/usr/bin/tasks")), None);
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
    drop(file);
    assert_eq!(waiting(), 0);
}
