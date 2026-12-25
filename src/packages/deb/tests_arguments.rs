//! Pattern: Test Double - no package name and no path is ever read as an option: a name that looks like one (`-y`) is refused by its
//! type, and a crafted name or path that passes the type comes after `--` in EVERY call of `dpkg`, `dpkg-query`, `dpkg-deb` and `apt-get`.
use std::path::Path;

use fs_kernel_os::{PackageName, PackageSystem as _};

use crate::packages::deb::test_kit::Bench;
use crate::packages::deb::test_stage::{order, staged};

/// A name the type takes that would still hurt as an option word: it must only ever appear behind `--`.
const CRAFTED: &str = "qa--all";

/// `--` comes right before `word`, the last of `args`.
fn right_behind_the_end_of_options(args: &[String], word: &str) {
    assert_eq!(args.last().map(String::as_str), Some(word), "{args:?}");
    assert_eq!(args[args.len() - 2], "--", "{args:?}");
}

#[test]
fn a_name_like_an_option_is_refused_by_the_type() {
    for bad in ["-W", "--purge", "-y"] {
        assert!(PackageName::new(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_crafted_name_comes_after_the_end_of_options_in_the_question_and_the_removal() {
    let bench = Bench::new();
    let crafted = PackageName::new(CRAFTED).expect("the type takes it");
    bench.set(|s| {
        s.installed.insert(CRAFTED.into(), "1.0.0".into());
    });
    let _ = bench.deb().state(&crafted);
    for call in bench.calls() {
        right_behind_the_end_of_options(&call.args, CRAFTED);
    }
    assert!(bench.native.remove(&crafted, &*bench.root).is_ok());
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    right_behind_the_end_of_options(&runs[0].args, CRAFTED);
}

#[test]
fn a_crafted_path_comes_after_the_end_of_options() {
    let bench = Bench::new();
    let _ = bench.deb().owner_of(Path::new("-W"));
    let calls = bench.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, "/usr/bin/dpkg");
    assert_eq!(calls[0].args[calls[0].args.len() - 2], "--");
    assert!(calls[0].args.last().is_some_and(|a| a.ends_with("/-W")));
}

#[test]
fn the_file_of_the_question_and_of_apt_come_after_the_end_of_options() {
    let bench = Bench::new();
    let bytes = staged("tasks|1.0.0");
    let tasks = PackageName::new("tasks").expect("a name");
    assert!(
        bench
            .native
            .place(&order(&tasks, &bytes), &*bench.root)
            .is_ok()
    );
    let asked: Vec<_> = bench
        .calls()
        .into_iter()
        .filter(|c| c.program == "/usr/bin/dpkg-deb")
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].args[1], "--");
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    right_behind_the_end_of_options(&runs[0].args, &asked[0].args[2]);
}

#[test]
fn a_private_folder_behind_a_link_never_reaches_apt() {
    // the folder itself is no link (the private file refuses that), but a level above it is: the file is not its own real path
    let tmp = tempfile::tempdir().expect("a folder");
    std::fs::create_dir(tmp.path().join("real")).expect("a folder");
    std::os::unix::fs::symlink(tmp.path().join("real"), tmp.path().join("link")).expect("a link");
    let behind = tmp.path().join("link").join("files");
    let bench = Bench::built(|deb| deb.in_folder(&behind));
    let bytes = staged("tasks|1.0.0");
    let tasks = PackageName::new("tasks").expect("a name");
    let refused = bench
        .native
        .place(&order(&tasks, &bytes), &*bench.root)
        .unwrap_err();
    assert_eq!(refused.kind(), fs_kernel_os::OsRefusalKind::Forbidden);
    assert!(bench.as_root().is_empty());
}
