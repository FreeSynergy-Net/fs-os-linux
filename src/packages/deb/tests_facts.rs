//! Pattern: Test Double - what `dpkg-deb` and `dpkg-query` say: the version of a file counts without epoch and revision, a file that
//! cannot be read never reaches `apt-get`, the status of an installed package, the owner of a path.
use std::path::Path;

use fs_kernel_os::{OsRefusalKind, PackageSystem as _, Presence, Version};

use crate::packages::deb::test_kit::{Bench, name};
use crate::packages::deb::tests_install::place;

#[test]
fn the_version_of_a_file_counts_without_epoch_and_revision() {
    for file in ["tasks|1.0.0-1", "tasks|2:1.0.0-0ubuntu3", "tasks|1:1.0.0"] {
        assert_eq!(place(&Bench::new(), file), Ok(()), "{file}");
    }
    let bench = Bench::new();
    // the order of the control file, not of the question
    bench.set(|s| s.file = Some((0, "Version: 1.0.0-1\nPackage: other\n".into())));
    assert_eq!(place(&bench, "x"), Err("not-the-named-package".into()));
    for file in ["tasks|2.0.0-1", "tasks|x:1.0.0", "tasks|1.0.0-rc.1-1"] {
        bench.set(|s| s.file = None);
        assert_eq!(
            place(&bench, file),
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
        assert_eq!(
            place(&bench, "x"),
            Err("unreadable-package".into()),
            "{out}"
        );
    }
    bench.set(|s| s.file = Some((2, String::new())));
    assert_eq!(place(&bench, "x"), Err("dpkg-deb 2: boom".into()));
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn the_system_says_what_is_installed_and_whose_a_file_is() {
    let bench = Bench::new();
    let says = |code, out: &str| bench.set(|s| s.query = Some((code, out.into())));
    let deb = bench.deb();
    says(0, "ii |0.1.0~rc.6\n");
    assert_eq!(deb.installed_version(&name()), Version::parse("0.1.0-rc.6"));
    // removed, its configuration left behind: not installed
    says(0, "rc |1.0.0\n");
    let refused = bench.native.remove(&name(), &*bench.root).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::NotFound);
    // half installed: there, with a version that does not count
    says(0, "iF |1.0.0\n");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.state(&name()).unwrap(), Presence::Unknown);
    says(2, "");
    let refused = bench.native.remove(&name(), &*bench.root).unwrap_err();
    assert_eq!(refused.detail(), "dpkg-query: boom");
    says(0, "tasks: /usr/bin/tasks\n");
    assert_eq!(
        deb.owner_of(Path::new("/usr/bin/tasks")),
        Some("tasks: /usr/bin/tasks".into())
    );
    says(1, "");
    assert_eq!(deb.installed_version(&name()), None);
    assert_eq!(deb.owner_of(Path::new("/usr/bin/tasks")), None);
    assert!(bench.as_root().is_empty());
}
