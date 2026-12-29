//! Pattern: Test Double - the word `package.list` on this object against pretended answers of `rpm -qa`: every installed package
//! with its version, a name with two instances, a line that does not read, a list over the bound, a failing `rpm`.
use fs_core_value::CheckedName as _;
use fs_os_contract::{MAX_LISTED, PackageSystem, Reach};

use crate::packages::rpm::list::read;
use crate::packages::rpm::test_kit::Bench;

#[test]
fn this_system_says_it_lists_everything() {
    assert_eq!(Bench::new().rpm().reach(), Reach::All);
}

#[test]
fn every_installed_package_is_listed_with_its_version() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("tasks".into(), "1.0.0".into());
        s.installed.insert("bash".into(), "5.2".into());
    });
    let list = bench.rpm().list_installed().unwrap();
    let seen: Vec<(&str, Option<&str>)> = list
        .records()
        .iter()
        .map(|r| (r.name().as_str(), r.version().map(|v| v.as_str())))
        .collect();
    assert_eq!(seen, [("bash", Some("5.2")), ("tasks", Some("1.0.0"))]);
}

#[test]
fn a_name_with_two_instances_is_one_record_without_a_version() {
    let found = read("kernel|6.1\nkernel|6.2\nbash|5.2\n").unwrap();
    let seen: Vec<(&str, Option<&str>)> = found
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_deref()))
        .collect();
    assert_eq!(seen, [("bash", Some("5.2")), ("kernel", None)]);
}

#[test]
fn one_line_that_does_not_read_refuses_the_whole_list() {
    for out in [
        "bash|5.2\nno separator\n",
        "bash|5.2\n|1.0\n",
        "bash|5.2\n-x|1.0\n",
    ] {
        assert!(read(out).is_err(), "{out:?}");
    }
}

#[test]
fn a_list_over_the_bound_is_refused_not_cut() {
    let long = "a|1\n".repeat(MAX_LISTED + 2);
    assert!(read(&long).is_err());
}

#[test]
fn a_failing_rpm_lists_nothing() {
    let bench = Bench::new();
    bench.set(|s| s.query = Some((2, "garbage".into())));
    assert!(bench.rpm().list_installed().is_err());
}

#[test]
fn the_list_costs_a_constant_number_of_calls() {
    let bench = Bench::new();
    bench.set(|s| {
        for n in 0..50 {
            s.installed.insert(format!("p{n}"), "1".into());
        }
    });
    bench.rpm().list_installed().unwrap();
    assert!(bench.calls().len() <= 3, "{}", bench.calls().len());
}
