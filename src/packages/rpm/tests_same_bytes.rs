//! Pattern: Test Double - `dnf` installs the SAME bytes whose facts `rpm -qp` read: a file swapped between the read and the install
//! is refused and nothing runs as root; only the sealed constructors exist outside the tests.
use std::path::Path;
use std::sync::Arc;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::RootNode;
use fs_os_contract::{OsRefusalKind, PackageSystem};

use crate::packages::rpm::Rpm;
use crate::packages::rpm::test_kit::{Bench, name};
use crate::packages::rpm::test_stage::{order, staged};

#[test]
fn a_file_swapped_after_its_facts_were_read_never_reaches_dnf() {
    let bench = Bench::new();
    bench.set(|s| s.swap = Some("tasks|1.0.0 planted".into()));
    let bytes = staged("tasks|1.0.0");
    let tasks = name();
    let refused = bench
        .native
        .place(&order(&tasks, &bytes), &*bench.root)
        .unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::Forbidden);
    assert_eq!(refused.detail(), "file-changed-since-prepared");
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_swapped_file_among_several_stops_the_one_run_of_dnf() {
    let bench = Bench::new();
    bench.set(|s| s.swap = Some("other|9.9.9".into()));
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let done = bench.native.place_together(&orders, &*bench.root);
    let refused = done.expect("one run for several files").unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::Forbidden);
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_file_changed_before_it_is_asked_is_never_read_by_rpm() {
    let bench = Bench::new();
    let prepared = bench
        .rpm()
        .prepare(&name(), b"tasks|1.0.0")
        .expect("written");
    let path = prepared.operand().expect("a file").to_owned();
    std::fs::write(&path, b"tasks|6.6.6").expect("a swap");
    assert_eq!(
        prepared.holds().map_err(|r| r.detail().to_owned()),
        Err("file-changed-since-prepared".to_owned())
    );
    assert!(!bench.calls().iter().any(|c| c.args[0] == "-qp"));
    drop(prepared);
    assert!(bench.clean());
    // once the file is gone the object forgets it: a file of that name is not one it wrote
    std::fs::write(&path, b"tasks|1.0.0").expect("a file");
    let refused = bench
        .rpm()
        .prepared
        .unchanged(Path::new(&path))
        .unwrap_err();
    assert_eq!(refused.detail(), "file-not-prepared");
    std::fs::remove_file(&path).expect("tidy");
}

#[test]
fn no_constructor_outside_the_tests_builds_an_unsealed_object() {
    let places = || -> Arc<RootNode> { Arc::new(RootNode) };
    let dir = Path::new("/nowhere");
    let sealed = Rpm::sealed(dir, places(), &["channel"]).expect("a plain id");
    assert!(sealed.sealed.is_some() && sealed.trusted.is_none());
    let key = fs_os_contract::Fingerprint::parse(&"a".repeat(40)).expect("a pin");
    let trusting = Rpm::sealed_trusting(dir, places(), &[], key).expect("no ids");
    assert!(trusting.sealed.is_some() && trusting.trusted.is_some());
}
