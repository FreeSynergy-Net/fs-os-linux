//! Pattern: Test Double - the word `package.list` on the kind `deb` against pretended answers of `dpkg-query`: every package with the
//! status `ii`, a removed one that is not listed, a name there twice, a line that does not read, a list over the bound.
use fs_core_value::CheckedName as _;
use fs_os_contract::{MAX_LISTED, PackageSystem as _, Reach};

use crate::packages::deb::list::read;
use crate::packages::deb::test_kit::Bench;

#[test]
fn this_system_says_it_lists_everything() {
    let bench = Bench::new();
    assert_eq!(bench.object.system().reach(), Reach::All);
}

#[test]
fn every_installed_package_is_listed_and_its_origin_is_unknown() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0-1".into());
        s.installed.insert("bash".into(), "5.2-3".into());
    });
    let list = bench.object.system().list_installed().unwrap();
    let seen: Vec<(&str, Option<&str>)> = list
        .records()
        .iter()
        .map(|r| (r.name().as_str(), r.version().map(|v| v.as_str())))
        .collect();
    assert_eq!(seen, [("bash", Some("5.2")), ("tasks", Some("1.0.0"))]);
    assert!(
        list.records()
            .iter()
            .all(|r| matches!(r.origin(), fs_os_contract::Origin::Unknown))
    );
}

#[test]
fn a_removed_package_with_its_configuration_left_is_not_listed() {
    let found = read("rc |old|1.0\nii |bash|5.2\niF |half|1.0\n").unwrap();
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["bash", "half"]);
}

#[test]
fn a_name_for_two_architectures_is_one_record_without_a_version() {
    let found = read("ii |libc|2.40\nii |libc|2.40\n").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, None);
}

#[test]
fn one_line_that_does_not_read_refuses_the_whole_list() {
    for out in ["ii |bash|5.2\nno separator\n", "ii |bash|5.2\nii |-x|1.0\n"] {
        assert!(read(out).is_err(), "{out:?}");
    }
}

#[test]
fn a_list_over_the_bound_is_refused_not_cut() {
    assert!(read(&"ii |a|1\n".repeat(MAX_LISTED + 2)).is_err());
}

#[test]
fn a_failing_dpkg_query_lists_nothing() {
    let bench = Bench::new();
    // the pretended query answers with this for every question, so the list ends with an error code
    bench.set(|s| s.query = Some((2, String::new())));
    assert!(bench.object.system().list_installed().is_err());
}
