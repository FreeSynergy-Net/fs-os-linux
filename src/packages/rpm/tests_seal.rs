//! Pattern: Test Double - the pinned key: an install step is built only while the rpm db trusts the key; a step never names a key and
//! carries no repository, no flag and no weak-dependency word (the helper's compiled words hold them).
use fs_core_os::Fingerprint;
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;

use crate::packages::rpm::test_kit::Bench;
use crate::packages::rpm::test_stage::{order, staged};

const PIN: &str = "16a4a3ee563aef51fcf0c55ded7b57c4a1904342";

/// The object trusting `PIN`.
fn trusting() -> Bench {
    let key = Fingerprint::parse(PIN).unwrap();
    Bench::built(move |rpm| rpm.with_key(key))
}

/// The steps of `tasks` and `notes` together; the answer is the detail of the refusal, if there is one.
fn two_files(bench: &Bench) -> Result<usize, String> {
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    bench
        .native
        .commit(&orders)
        .map(|steps| steps.len())
        .map_err(|r| r.detail().to_owned())
}

/// A run on a system whose rpm db says `keys`, trusting `PIN`.
fn trusting_run(keys: &str) -> (Bench, Result<usize, String>) {
    let bench = trusting();
    let list = keys.to_owned();
    bench.set(|s| s.keys = list);
    let done = two_files(&bench);
    (bench, done)
}

#[test]
fn a_fresh_rpm_db_without_the_pinned_key_builds_no_step() {
    let (bench, done) = trusting_run(
        "4f50a6114cd5c6976a7f1179655a4b02f577861e Fedora (45) <fedora-45-primary@fedoraproject.org> public key\n",
    );
    assert_eq!(done, Err("key-missing".into()));
    assert!(bench.clean());
}

#[test]
fn the_pinned_key_in_the_rpm_db_lets_the_steps_be_built() {
    let (_, done) = trusting_run(
        "4f50a6114cd5c6976a7f1179655a4b02f577861e Fedora (45)\n16a4a3ee563aef51fcf0c55ded7b57c4a1904342 FreeSynergy Release <support@freesynergy.net> public key\n",
    );
    assert_eq!(done, Ok(2));
}

#[test]
fn a_db_that_cannot_be_asked_builds_no_step() {
    let bench = trusting();
    bench.set(|s| s.keys = String::new());
    assert_eq!(two_files(&bench), Err("key-missing".into()));
}

#[test]
fn a_pin_must_be_forty_hex_digits() {
    assert!(Fingerprint::parse(PIN).is_some());
    // the contract type takes lower-case digits only: no spaces, no upper case
    assert!(Fingerprint::parse("16A4A3EE563AEF51FCF0C55DED7B57C4A1904342").is_none());
    assert!(Fingerprint::parse("16A4A3EE").is_none());
    assert!(Fingerprint::parse(&PIN.replace('1', "z")).is_none());
}
