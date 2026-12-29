//! Pattern: Test Double - the batch question: ONE `rpm` call for all states, ONE for the signatures, at most one more for the older
//! tags, however many names are asked. The 9-second bug of 23.12.2026 (one process per row) is red here.
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::{Origin, PackageSystem, Presence};

use crate::packages::rpm::test_kit::Bench;

/// The most external commands a listing of any length may start: states, signatures, signatures of the older tags.
const MOST_COMMANDS: usize = 3;

fn names(count: usize) -> Vec<PackageName> {
    (0..count)
        .map(|i| PackageName::parse(&format!("fs-package-{i}")).unwrap())
        .collect()
}

fn install(bench: &Bench, names: &[PackageName]) {
    bench.set(|s| {
        for name in names {
            s.installed.insert(name.as_str().to_owned(), "1.0.0".into());
        }
    });
}

fn all_known(facts: &[(PackageName, fs_os_contract::Fact)]) -> bool {
    facts
        .iter()
        .all(|(_, fact)| matches!(fact, Ok((Presence::Present(_), Origin::Known { .. }))))
}

#[test]
fn two_hundred_installed_names_are_two_commands() {
    let bench = Bench::new();
    let all = names(200);
    install(&bench, &all);
    let facts = bench.rpm().facts(&all);
    assert_eq!(facts.len(), 200);
    assert!(all_known(&facts));
    assert!(
        bench.calls().len() <= MOST_COMMANDS,
        "{} commands",
        bench.calls().len()
    );
    assert_eq!(bench.calls().len(), 2);
    assert!(bench.calls().iter().all(|c| c.program == "/usr/bin/rpm"));
}

#[test]
fn two_hundred_names_with_the_older_tags_only_are_three_commands() {
    let bench = Bench::new();
    let all = names(200);
    install(&bench, &all);
    bench.set(|s| s.origin.old_only = true);
    let facts = bench.rpm().facts(&all);
    assert!(all_known(&facts));
    assert_eq!(bench.calls().len(), 3);
}

#[test]
fn two_hundred_absent_names_are_one_command_and_no_origin_is_asked() {
    let bench = Bench::new();
    let all = names(200);
    let facts = bench.rpm().facts(&all);
    assert!(
        facts
            .iter()
            .all(|(_, f)| *f == Ok((Presence::Absent, Origin::Unknown)))
    );
    assert_eq!(bench.calls().len(), 1);
}

#[test]
fn a_mixed_list_keeps_its_order_and_asks_the_signatures_of_the_installed_only() {
    let bench = Bench::new();
    let all = names(200);
    // every third one is installed
    install(&bench, &all.iter().step_by(3).cloned().collect::<Vec<_>>());
    let facts = bench.rpm().facts(&all);
    for (index, ((name, fact), asked)) in facts.iter().zip(&all).enumerate() {
        assert_eq!(name, asked);
        let (state, origin) = fact.clone().unwrap();
        if index % 3 == 0 {
            assert!(matches!(
                (&state, &origin),
                (Presence::Present(_), Origin::Known { .. })
            ));
        } else {
            assert_eq!((state, origin), (Presence::Absent, Origin::Unknown));
        }
    }
    assert_eq!(bench.calls().len(), 2);
}

#[test]
fn a_system_that_cannot_be_asked_refuses_every_name() {
    let bench = Bench::new();
    bench.set(|s| s.query = Some((2, String::new())));
    let all = names(5);
    let facts = bench.rpm().facts(&all);
    assert!(facts.iter().all(|(_, f)| f.is_err()));
    assert_eq!(bench.calls().len(), 1);
}

/// The test itself must be able to see a loop: one question per name is what the old listing did, and it counts one command per row.
#[test]
fn a_loop_per_name_is_what_the_count_catches() {
    let bench = Bench::new();
    let all = names(200);
    install(&bench, &all);
    for name in &all {
        bench.rpm().state(name).unwrap();
        bench.rpm().origin(name).unwrap();
    }
    assert!(bench.calls().len() > MOST_COMMANDS);
    assert_eq!(bench.calls().len(), 400);
}

#[test]
fn no_name_is_no_command() {
    let bench = Bench::new();
    assert_eq!(bench.rpm().facts(&[]).len(), 0);
    assert_eq!(bench.calls().len(), 0);
}
