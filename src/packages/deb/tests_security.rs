//! The security rows of the kind: typed arguments, the one reviewed flag list (K10), names that are no files (K8), the tool and its two
//! lists as constants of the kind, and every ending of an elevated run that is not a success.
//!
//! Pattern: Specification rows - new in this crate, over the rows of the old kind. K9 (a root-owned staging copy re-measured before
//! `apt-get` reads it) is a card; until it exists the kind refuses every elevated local-file install in code (row in tests.rs). Written with AI help (Claude Sonnet 5.5).
use std::path::{Path, PathBuf};

use fs_core_os::{Argument, OsRefusalKind, PackageSystem as _};
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::deb::{
    Deb, flags,
    test_kit::{Bench, name},
    tool,
};

fn words(arguments: &[Argument]) -> Vec<&'static str> {
    arguments
        .iter()
        .filter_map(|a| match a {
            Argument::Flag(word) => Some(*word),
            _ => None,
        })
        .collect()
}

#[test]
fn k10_the_flags_are_one_reviewed_list_and_nothing_else_is_a_flag() {
    assert_eq!(flags::REVIEWED, ["install", "-y", "--no-remove", "remove"]);
    let bench = Bench::new();
    let deb = bench.object.system();
    let file = bench.files.join("x.deb");
    std::fs::create_dir_all(&bench.files).unwrap();
    std::fs::write(&file, b"x").unwrap();
    let install = deb.install_arguments(&[&file]).unwrap();
    let remove = Deb::remove_arguments(&name());
    for word in words(&install).into_iter().chain(words(&remove)) {
        assert!(flags::REVIEWED.contains(&word), "{word} is not reviewed");
    }
    assert_eq!(words(&install), ["install", "-y", "--no-remove"]);
    assert_eq!(words(&remove), ["remove", "-y"]);
}

#[test]
fn the_marker_stands_before_the_first_positional_in_every_run() {
    let bench = Bench::new();
    let file = bench.files.join("x.deb");
    std::fs::create_dir_all(&bench.files).unwrap();
    std::fs::write(&file, b"x").unwrap();
    let install = bench.object.system().install_arguments(&[&file]).unwrap();
    let remove = Deb::remove_arguments(&name());
    for run in [install, remove] {
        let marker = run
            .iter()
            .position(|a| *a == Argument::EndOfOptions)
            .unwrap();
        let first = run
            .iter()
            .position(|a| matches!(a, Argument::File(_) | Argument::Package(_)))
            .unwrap();
        assert!(marker < first);
        assert_eq!(
            run.iter().filter(|a| **a == Argument::EndOfOptions).count(),
            1
        );
    }
}

#[test]
fn only_a_regular_file_of_the_private_place_is_handed_to_apt() {
    let bench = Bench::new();
    let deb = bench.object.system();
    std::fs::create_dir_all(&bench.files).unwrap();
    let refused = |path: &Path| deb.install_arguments(&[path]).unwrap_err().kind();
    // outside the place, relative, missing, a folder, a link to a file outside
    assert_eq!(
        refused(Path::new("/usr/bin/apt-get")),
        OsRefusalKind::Forbidden
    );
    assert_eq!(refused(Path::new("x.deb")), OsRefusalKind::Forbidden);
    assert_eq!(
        refused(&bench.files.join("missing.deb")),
        OsRefusalKind::Forbidden
    );
    assert_eq!(refused(&bench.files), OsRefusalKind::Forbidden);
    let link = bench.files.join("link.deb");
    std::os::unix::fs::symlink("/usr/bin/apt-get", &link).unwrap();
    assert_eq!(refused(&link), OsRefusalKind::Forbidden);
    // a dot part in the path is no real path
    let dotted: PathBuf = bench.files.join(".").join("a.deb");
    std::fs::write(bench.files.join("a.deb"), b"x").unwrap();
    assert_eq!(refused(&dotted), OsRefusalKind::Forbidden);
}

#[test]
fn k8_a_name_that_looks_like_a_file_is_never_a_name_and_never_reaches_apt() {
    for text in ["tasks.deb", "Tasks.DEB", "tasks.rpm", "tasks.tar.gz"] {
        // the one refusal of the value crate for a name that ends like a package file
        assert_eq!(
            PackageName::parse(text).unwrap_err(),
            fs_core_value::ValueProblem::NotInList,
            "{text}"
        );
    }
    for text in ["-tasks", ".tasks", "a/b", "../x", "a b"] {
        assert_eq!(
            PackageName::parse(text).unwrap_err(),
            fs_core_value::ValueProblem::Character,
            "{text}"
        );
    }
    // the control file of a package can name it so: it is refused as unreadable, before apt is asked
    let bench = Bench::new();
    bench.set(|s| s.file = Some((0, "Package: tasks.deb\nVersion: 1.0.0\n".into())));
    assert_eq!(bench.place("x"), Err("unreadable-package".into()));
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn what_apt_received_is_typed_flags_marker_then_the_name_and_a_local_file_never_arrives() {
    let bench = Bench::new();
    assert!(bench.place("tasks|1.0.0").is_err());
    assert!(bench.as_root().is_empty());
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
    });
    bench.object.remove(&name(), bench.privilege()).unwrap();
    let kinds = |ran: &fs_core_os::kit::Ran| -> Vec<&'static str> {
        ran.typed
            .iter()
            .map(|a| match a {
                Argument::Flag(_) => "flag",
                Argument::EndOfOptions => "marker",
                Argument::Package(_) => "package",
                Argument::File(_) => "file",
                _ => "other",
            })
            .collect()
    };
    assert_eq!(
        kinds(&bench.as_root()[0]),
        ["flag", "flag", "marker", "package"]
    );
}

#[test]
fn a_run_that_timed_out_or_failed_is_refused_on_removal_and_leaves_no_file() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
        s.timeout = true;
    });
    let refused = bench.object.remove(&name(), bench.privilege()).unwrap_err();
    assert_eq!(refused.detail(), "apt-get did not end");
    assert!(bench.clean());
}

#[test]
fn card_9_the_tool_path_is_a_constant_of_this_kind() {
    assert_eq!(tool::APT, "/usr/bin/apt-get");
}

#[test]
fn the_real_proof_of_apt_either_names_apt_or_refuses_as_cannot_prove() {
    match tool::prove() {
        Ok(proved) => assert_eq!(proved.identity().path(), Path::new("/usr/bin/apt-get")),
        Err(refused) => assert_eq!(refused.kind(), OsRefusalKind::CannotProve),
    }
}

#[test]
fn a_deb_is_named_deb_and_asks_for_the_remaining_questions_closed() {
    let bench = Bench::new();
    let deb = bench.object.system();
    assert_eq!(deb.name().as_str(), "deb");
    // what this kind does not say stays fail closed (the defaults of the trait)
    assert!(!deb.at_work().settled());
    assert_eq!(
        deb.files(&name()).unwrap_err().kind(),
        OsRefusalKind::Unsupported
    );
}
