//! Pattern: Test Double - the requires question and the provides question over a pretended `rpm`.
use fs_os_contract::OsRefusalKind;
use fs_os_contract::Staged;

use crate::packages::rpm::test_kit::Bench;
use crate::packages::rpm::{Capability, Provision, Relation, Requirement, Requirements};

fn cap(text: &str) -> Capability {
    Capability::parse(text).unwrap()
}

fn staged(_: &Bench) -> Staged {
    crate::packages::rpm::test_stage::staged("tasks|1.0.0")
}

fn plain(text: &str) -> Requirement {
    Requirement::parse(text).unwrap()
}

#[test]
fn the_lines_of_rpm_become_objects() {
    assert_eq!(
        plain("fs-module-x"),
        Requirement::Plain(cap("fs-module-x"), None)
    );
    let Requirement::Plain(name, Some((relation, version))) = plain("fs-module-x >= 1:2.0-1")
    else {
        panic!("a versioned requirement");
    };
    assert_eq!(name.as_str(), "fs-module-x");
    assert_eq!(relation, Relation::GreaterOrEqual);
    assert_eq!(version.as_str(), "1:2.0-1");
    assert_eq!(plain("/bin/sh").capability().unwrap().as_str(), "/bin/sh");
    assert!(matches!(plain("(a if b)"), Requirement::Rich(_)));
    assert!(
        plain("rpmlib(CompressedFileNames) <= 3.0.4-1")
            .capability()
            .is_some()
    );
    for bad in ["", "a >=", "a ?? 1", "a = 1 2"] {
        assert!(Requirement::parse(bad).is_none(), "{bad}");
    }
    for bad in ["", "-x", "a b", "(a)", "a\nb"] {
        assert!(Capability::parse(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn the_requirements_of_a_checked_file_are_read_as_the_person() {
    let bench = Bench::new();
    bench.set(|s| s.requires = Some((0, "fs-module-x\n/bin/sh\nfs-lib-y >= 1.0\n\n".into())));
    let all = bench.rpm().of(&staged(&bench)).unwrap();
    let names: Vec<_> = all
        .iter()
        .filter_map(|r| r.capability())
        .map(Capability::as_str)
        .collect();
    assert_eq!(names, ["fs-module-x", "/bin/sh", "fs-lib-y"]);
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_broken_answer_is_a_refusal_never_an_empty_list() {
    let bench = Bench::new();
    for answer in [(1, String::new()), (0, "a b c d\n".to_owned())] {
        bench.set(|s| s.requires = Some(answer.clone()));
        assert!(bench.rpm().of(&staged(&bench)).is_err());
    }
    assert!(bench.clean());
}

#[test]
fn bytes_that_are_not_the_verified_file_cannot_even_be_staged() {
    // 0.7.0: the stage itself refuses other bytes under a proof, so the question can never be asked of them.
    let other = crate::packages::rpm::prepared::digest_of(b"something else");
    let signer = fs_os_contract::Fingerprint::parse(&"0".repeat(40)).expect("a fingerprint");
    assert!(Staged::new(b"tasks|1.0.0".to_vec(), &other, signer).is_err());
}

#[test]
fn a_failed_question_is_a_failed_refusal_with_its_detail() {
    let bench = Bench::new();
    bench.set(|s| s.requires = Some((1, "boom".to_owned())));
    let refusal = bench.rpm().of(&staged(&bench)).unwrap_err();
    assert_eq!(refusal.kind(), OsRefusalKind::Failed);
    assert!(refusal.detail().contains("boom"));
    assert!(bench.clean());
}

#[test]
fn provided_is_missing_only_in_the_words_of_rpm() {
    let bench = Bench::new();
    bench.set(|s| s.provides.push("fs-module-x".into()));
    assert_eq!(
        bench.rpm().provided(&cap("fs-module-x")).unwrap(),
        Provision::Provided
    );
    assert_eq!(
        bench.rpm().provided(&cap("fs-module-z")).unwrap(),
        Provision::Missing
    );
}

#[test]
fn what_a_checked_file_provides_and_what_is_installed_provides_is_read_with_its_version() {
    let bench = Bench::new();
    bench.set(|s| {
        s.says = (
            "freesynergy-form-source = 2\ntasks = 1.0.0-1\n".into(),
            "freesynergy-form-source = 2\nfs-starter  \n".into(),
        );
        s.provides = vec!["freesynergy-form-source".into()];
    });
    let file = bench.rpm().provides(&staged(&bench)).unwrap();
    assert_eq!(file[0], plain("freesynergy-form-source = 2"));
    assert_eq!(file.len(), 2);
    let there = bench
        .rpm()
        .versions(&cap("freesynergy-form-source"))
        .unwrap();
    assert_eq!(
        there,
        [plain("freesynergy-form-source = 2"), plain("fs-starter")]
    );
    assert!(bench.as_root().is_empty() && bench.clean());
}
