//! Pattern: Test Double - a step names the SAME bytes whose facts `rpm -qp` read: a file swapped between the read and the install
//! is refused and no step is built.
use std::path::Path;

use fs_core_os::{OsRefusalKind, PackageSystem};
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::rpm::Rpm;
use crate::packages::rpm::test_kit::{Bench, name};
use crate::packages::rpm::test_stage::{order, staged};

#[test]
fn a_file_swapped_after_its_facts_were_read_never_becomes_a_step() {
    let bench = Bench::new();
    bench.set(|s| s.swap = Some("tasks|1.0.0 planted".into()));
    let bytes = staged("tasks|1.0.0");
    let tasks = name();
    let refused = bench.native.place(&order(&tasks, &bytes)).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::Forbidden);
    assert_eq!(refused.detail(), "file-changed-since-prepared");
    assert!(bench.clean());
}

#[test]
fn a_swapped_file_among_several_answers_no_step() {
    let bench = Bench::new();
    bench.set(|s| s.swap = Some("other|9.9.9".into()));
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    let refused = bench.native.commit(&orders).unwrap_err();
    assert_eq!(refused.kind(), OsRefusalKind::Forbidden);
    assert!(bench.clean());
}

#[test]
fn a_file_changed_before_it_is_asked_is_never_read_by_rpm() {
    let bench = Bench::new();
    let prepared = bench
        .rpm()
        .prepare(&name(), b"tasks|1.0.0")
        .expect("written");
    let path = std::fs::read_dir(bench.tmp.path().join("files"))
        .expect("the folder")
        .next()
        .expect("the waiting file")
        .expect("an entry")
        .path();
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
fn the_pinned_key_is_kept_only_by_the_trusting_constructor() {
    let dir = Path::new("/nowhere");
    assert!(Rpm::new(dir).trusted.is_none());
    let key = fs_core_os::Fingerprint::parse(&"a".repeat(40)).expect("a pin");
    assert!(Rpm::trusting(dir, key).trusted.is_some());
}
