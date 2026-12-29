//! Pattern: Test Double - the answers of `package.origin` on this object against pretended answers of `rpm`: a v4 key id, a v6
//! fingerprint, several signatures, instances that disagree, text that does not parse, a failing program, and the rows K13 of the kit.
use std::sync::Arc;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_lib_system_program::fake::Fake;
use fs_lib_system_program::{Ended, NotStarted};
use fs_os_contract::RootNode;
use fs_os_contract::kit::check_package_origin;
use fs_os_contract::{Fingerprint, KeyId, Origin, PackageSystem, SignatureClaim};

use crate::packages::rpm::Rpm;
use crate::packages::rpm::test_kit::{Bench, System};

pub(crate) const ID: &str = "RSA/SHA512, Wed Dec 23 03:43:04 2026, Key ID 2134001a0c2f46c8";
const FULL: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// One pretended answer: exit code and output; `None`: the program says the tag does not exist.
type Answer = Option<(i32, String)>;

/// What the pretended system answers to the two questions about signatures.
#[derive(Default)]
pub(crate) struct Says {
    /// `Some((rpm 6 answer, rpm 4 answer))`: the same text whatever names are asked; `None`: made from what is installed.
    pub(crate) fixed: Option<(Answer, Answer)>,
    /// With `fixed` unset: the rpm 6 tag is unknown, only the header signatures of rpm 4 are there.
    pub(crate) old_only: bool,
}

pub(crate) fn answer(system: &System, program: &str, args: &[&str]) -> Option<Ended> {
    let said = |said: &Answer| {
        let (code, out) = said.clone().unwrap_or((1, String::new()));
        Some(Ended::new(
            Some(code),
            &out,
            "error: incorrect format: unknown tag",
        ))
    };
    let old = args.iter().any(|a| a.contains("RSAHEADER"));
    let new = args.iter().any(|a| a.contains("OPENPGP"));
    if program != "/usr/bin/rpm" || !(old || new) {
        return None;
    }
    if let Some((rpm6, rpm4)) = &system.origin.fixed {
        return said(if new { rpm6 } else { rpm4 });
    }
    if new && system.origin.old_only {
        return said(&None);
    }
    let after = args
        .iter()
        .position(|a| *a == "--")
        .map_or(args.len(), |i| i + 1);
    let tail = if new { "" } else { "(none)\n" };
    let lines: Vec<String> = args[after..]
        .iter()
        .map(|name| {
            if system.installed.contains_key(*name) {
                format!("@{name}\n{ID}\n{tail}")
            } else {
                format!("package {name} is not installed\n")
            }
        })
        .collect();
    let missing = args[after..]
        .iter()
        .any(|n| !system.installed.contains_key(*n));
    let out = lines.concat();
    Some(Ended::new(Some(i32::from(missing)), &out, ""))
}

fn ask(bench: &Bench, record: &str) -> Origin {
    bench
        .rpm()
        .origin(&PackageName::parse(record).unwrap())
        .expect("a question is answered")
}

fn says(bench: &Bench, new: Answer, old: Answer) {
    bench.set(|s| {
        s.origin = Says {
            fixed: Some((new, old)),
            ..Says::default()
        }
    });
}

fn own(said: Option<(i32, &str)>) -> Answer {
    said.map(|(code, out)| (code, out.to_owned()))
}

fn key(text: &str) -> SignatureClaim {
    SignatureClaim::KeyId(KeyId::parse(text).unwrap())
}

#[test]
fn a_v6_fingerprint_and_several_signatures_are_read() {
    let bench = Bench::new();
    let out =
        format!("@tasks\n{ID}\nEdDSA/SHA512, Wed Dec 23 03:43:47 2026, Key fingerprint {FULL}\n");
    says(&bench, own(Some((0, &out))), None);
    let full = SignatureClaim::Fingerprint(Fingerprint::parse(FULL).unwrap());
    // both are read (the order is the sorted one) and the full fingerprint names the signer of a version 6 key
    let known = Origin::Known {
        signatures: vec![full, key("2134001a0c2f46c8")],
        repo: None,
    };
    assert_eq!(ask(&bench, "tasks"), known);
    assert!(known.signed_by(&Fingerprint::parse(FULL).unwrap()));
}

#[test]
fn instances_that_do_not_agree_on_the_signer_are_unknown() {
    let bench = Bench::new();
    let other = ID.replace("2134001a0c2f46c8", "655a4b02f577861e");
    for out in [
        format!("@tasks\n{ID}\n@tasks\n{other}\n"),
        format!("@tasks\n{ID}\n@tasks\n(none)\n"),
    ] {
        says(&bench, own(Some((0, &out))), None);
        assert_eq!(ask(&bench, "tasks"), Origin::Unknown, "{out:?}");
    }
    says(
        &bench,
        own(Some((0, &format!("@tasks\n{ID}\n@tasks\n{ID}\n")))),
        None,
    );
    assert!(matches!(ask(&bench, "tasks"), Origin::Known { .. }));
}

#[test]
fn what_cannot_be_read_is_unknown() {
    let bench = Bench::new();
    for new in [
        Some((0, "")),
        Some((0, "@tasks\n(none)\n")),
        Some((
            0,
            "@tasks\nRSA/SHA512, Mi Dez 23 03:43:04 2026, Schluessel-ID 2134001a0c2f46c8\n",
        )),
        Some((0, "garbage\n")),
        Some((
            2,
            "@tasks\nRSA/SHA512, Wed Dec 23 03:43:04 2026, Key ID 2134001a0c2f46c8\n",
        )),
        None,
    ] {
        says(&bench, own(new), None);
        assert_eq!(ask(&bench, "tasks"), Origin::Unknown, "{new:?}");
    }
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn rpm_4_is_asked_with_the_header_signatures_when_the_tag_is_unknown() {
    let bench = Bench::new();
    says(
        &bench,
        None,
        own(Some((0, &format!("@tasks\n{ID}\n(none)\n")))),
    );
    assert_eq!(
        ask(&bench, "tasks"),
        Origin::Known {
            signatures: vec![key("2134001a0c2f46c8")],
            repo: None
        }
    );
}

#[test]
fn rpm_6_that_exits_0_without_a_claim_falls_back_to_the_header_signatures() {
    let bench = Bench::new();
    let old = format!("@tasks\n{ID}\n(none)\n");
    for new in ["", "@tasks\n", "@tasks\n(none)\n"] {
        says(&bench, own(Some((0, new))), own(Some((0, &old))));
        let known = Origin::Known {
            signatures: vec![key("2134001a0c2f46c8")],
            repo: None,
        };
        assert_eq!(ask(&bench, "tasks"), known, "{new:?}");
    }
    // both say nothing: unknown
    says(
        &bench,
        own(Some((0, ""))),
        own(Some((0, "@tasks\n(none)\n(none)\n"))),
    );
    assert_eq!(ask(&bench, "tasks"), Origin::Unknown);
    // an answer that cannot be trusted (instances disagree) is final: the old tags are not asked
    let other = ID.replace("2134001a0c2f46c8", "655a4b02f577861e");
    let bad = format!("@tasks\n{ID}\n@tasks\n{other}\n");
    says(&bench, own(Some((0, &bad))), own(Some((0, &old))));
    let before = bench.calls().len();
    assert_eq!(ask(&bench, "tasks"), Origin::Unknown);
    assert_eq!(bench.calls().len() - before, 1);
}

#[test]
fn a_name_that_starts_with_a_dash_is_no_package_name_and_never_reaches_the_programs() {
    let bench = Bench::new();
    assert!(PackageName::parse("-x").is_err());
    assert_eq!(bench.calls().len(), 0);
}

#[test]
fn the_rows_of_the_kit_hold() {
    let bench = Bench::new();
    bench.set(|s| {
        s.installed.insert("keyed".into(), "1.0.0".into());
    });
    let keyed = PackageName::parse("keyed").unwrap();
    let recorded = Origin::Known {
        signatures: vec![key("2134001a0c2f46c8")],
        repo: None,
    };
    let fake = Fake::new(|_, _| Err(NotStarted("not there".into())));
    let unaskable = Rpm::with_commander(
        std::path::Path::new("unused"),
        Arc::new(RootNode),
        Box::new(fake),
    );
    let rows = check_package_origin(
        bench.rpm(),
        (&keyed, &recorded),
        &PackageName::parse("silent").unwrap(),
        &unaskable,
    );
    assert_eq!(rows, [] as [&str; 0]);
}

#[test]
fn the_listing_path_starts_no_dnf_for_the_repository_hint() {
    let bench = Bench::new();
    says(&bench, own(Some((0, &format!("@tasks\n{ID}\n")))), None);
    // the signature claims stay, the repository hint is not asked (one dnf start per package is too slow for a listing)
    assert_eq!(
        ask(&bench, "tasks"),
        Origin::Known {
            signatures: vec![key("2134001a0c2f46c8")],
            repo: None
        }
    );
    let calls = bench.calls();
    assert!(calls.iter().all(|c| !c.program.starts_with("/usr/bin/dnf")));
    // the exact name after `--`, no shell; rpm as the person
    let rpm = calls
        .iter()
        .find(|c| c.args.iter().any(|a| a.contains("OPENPGP")))
        .unwrap();
    assert_eq!(rpm.program, "/usr/bin/rpm");
    assert_eq!(rpm.args[rpm.args.len() - 2..], ["--", "tasks"]);
    assert_eq!(bench.as_root().len(), 0);
}
