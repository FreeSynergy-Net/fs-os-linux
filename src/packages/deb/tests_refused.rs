//! Pattern: Test Double - a refused or failing file leaves nothing half done: nothing is handed to `apt-get`, the private file is
//! removed, and the system holds what it held before (a run that fails half way is the system's, the folder is clean either way).
use fs_kernel_os::{PackageName, PackageSystem as _};

use crate::packages::deb::test_kit::Bench;
use crate::packages::deb::test_stage::{order, staged};
use crate::packages::deb::tests_install::place;

#[test]
fn a_refused_file_leaves_nothing_half_done() {
    let bench = Bench::new();
    for file in ["other|1.0.0", "tasks|2.0.0"] {
        assert_eq!(place(&bench, file), Err("not-the-named-package".into()));
    }
    bench.set(|s| s.file = Some((1, String::new())));
    assert_eq!(place(&bench, "tasks|1.0.0"), Err("dpkg-deb 1: boom".into()));
    bench.set(|s| s.file = Some((0, "garbage".into())));
    assert_eq!(
        place(&bench, "tasks|1.0.0"),
        Err("unreadable-package".into())
    );
    assert!(bench.as_root().is_empty(), "nothing was handed to apt-get");
    assert!(bench.clean(), "the private file is removed");
    assert!(bench.system.lock().unwrap().installed.is_empty());
}

#[test]
fn a_failing_apt_leaves_nothing_installed_and_no_file() {
    let bench = Bench::new();
    bench.set(|s| s.fail_once = true);
    assert_eq!(place(&bench, "tasks|1.0.0"), Err("apt-get failed".into()));
    assert_eq!(bench.as_root().len(), 1);
    assert!(bench.clean());
    assert!(bench.system.lock().unwrap().installed.is_empty());
}

#[test]
fn a_run_that_fails_half_way_still_removes_every_private_file() {
    let bench = Bench::new();
    bench.set(|s| s.fail_after = Some(1));
    let names = ["tasks", "notes"].map(|n| PackageName::new(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let done = bench.native.place_together(&orders, &*bench.root);
    assert!(matches!(done, Some(Err(_))), "{done:?}");
    assert_eq!(bench.as_root().len(), 1);
    assert!(bench.clean());
    // the object forgets what it wrote: nothing of the run stays remembered
    assert!(bench.deb().state(&names[1]).is_ok());
}
