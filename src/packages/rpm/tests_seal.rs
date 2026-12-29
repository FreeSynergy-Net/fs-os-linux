//! Pattern: Test Double - the sealed run: no weak dependencies, the named repositories off, and (with a pinned key) a start only
//! while the rpm db trusts the key; a run never names a key for dnf to import.
use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::{Fingerprint, RepoId};

use crate::packages::rpm::dnf::KEY_GUARDS;
use crate::packages::rpm::test_kit::Bench;
use crate::packages::rpm::test_stage::{order, staged};

const REPOS: &str = "repo id   repo name    status\nfedora    Fedora 45    enabled\nchannel   Our channel  enabled\n";
const PIN: &str = "16a4a3ee563aef51fcf0c55ded7b57c4a1904342";

/// An object whose install runs are sealed, switching `off`, trusting `key` when there is one.
fn sealed(off: &[&'static str], key: Option<&str>) -> Bench {
    let off = off.to_vec();
    let key = key.map(|k| Fingerprint::parse(k).unwrap());
    Bench::built(move |rpm| {
        let rpm = rpm.sealing(off);
        match key {
            Some(key) => rpm.trusting(key),
            None => rpm,
        }
    })
}

/// The one run of `tasks` and `notes` together; the answer is the detail of the refusal, if there is one.
fn two_files(bench: &Bench) -> Result<(), String> {
    let names = ["tasks", "notes"].map(|n| PackageName::parse(n).unwrap());
    let files = names
        .clone()
        .map(|n| staged(&format!("{}|1.0.0", n.as_str())));
    let orders: Vec<_> = names.iter().zip(&files).map(|(n, f)| order(n, f)).collect();
    bench
        .native
        .place_together(&orders, &*bench.root)
        .expect("this system installs several files in one run")
        .map_err(|r| r.detail().to_owned())
}

#[test]
fn a_sealed_run_takes_no_weak_dependencies_and_not_the_named_repository() {
    let bench = sealed(&["channel", "absent"], None);
    bench.set(|s| s.repos = (0, REPOS.to_owned()));
    assert_eq!(two_files(&bench), Ok(()));
    let runs = bench.as_root();
    assert_eq!(runs.len(), 1);
    assert_eq!(
        runs[0].args[..3],
        ["install", "-y", "--setopt=metadata_expire=never"]
    );
    assert_eq!(runs[0].args[3..6], KEY_GUARDS);
    assert_eq!(
        runs[0].args[6..9],
        [
            "--setopt=install_weak_deps=False",
            "--disablerepo",
            "channel"
        ]
    );
    // a repository the system does not have is not named: dnf would refuse the whole run
    assert_eq!(runs[0].args[9], "--");
    assert_eq!(runs[0].args.len(), 10 + 2);
}

#[test]
fn a_system_without_the_repository_still_takes_no_weak_dependencies() {
    let bench = sealed(&["channel"], None);
    bench.set(|s| s.repos = (0, "repo id repo name status\nfedora F enabled\n".into()));
    assert_eq!(two_files(&bench), Ok(()));
    let args = &bench.as_root()[0].args;
    assert!(args.iter().any(|a| a == "--setopt=install_weak_deps=False"));
    assert!(!args.iter().any(|a| a.starts_with("--disablerepo")));
}

#[test]
fn repositories_that_cannot_be_asked_install_nothing() {
    let bench = sealed(&["channel"], None);
    bench.set(|s| s.repos = (1, String::new()));
    assert!(two_files(&bench).is_err());
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn a_repository_id_is_never_an_option() {
    for bad in ["", "-y", "a b", "x=1", "a*"] {
        assert_eq!(RepoId::parse(bad), None, "{bad}");
        let dir = std::path::Path::new("/nowhere");
        let places = std::sync::Arc::new(fs_os_contract::RootNode);
        let refused =
            crate::packages::rpm::Rpm::sealed(dir, places, &["channel", bad]).unwrap_err();
        assert_eq!(refused.detail(), "repository-id-not-plain", "{bad}");
    }
}

/// A sealed run of two files on a system whose rpm db says `keys`, trusting `PIN`.
fn trusting_run(keys: &str) -> (Bench, Result<(), String>) {
    let bench = sealed(&["channel"], Some(PIN));
    let list = keys.to_owned();
    bench.set(|s| {
        s.keys = list;
        s.repos = (0, REPOS.to_owned());
    });
    let done = two_files(&bench);
    (bench, done)
}

#[test]
fn a_fresh_rpm_db_without_the_pinned_key_refuses_and_runs_nothing() {
    let (bench, done) = trusting_run(
        "4f50a6114cd5c6976a7f1179655a4b02f577861e Fedora (45) <fedora-45-primary@fedoraproject.org> public key\n",
    );
    assert_eq!(done, Err("key-missing".into()));
    // no root run at all: a run never imports a key
    assert!(bench.as_root().is_empty() && bench.clean());
}

#[test]
fn the_pinned_key_in_the_rpm_db_lets_the_run_go() {
    let (bench, done) = trusting_run(
        "4f50a6114cd5c6976a7f1179655a4b02f577861e Fedora (45)\n16a4a3ee563aef51fcf0c55ded7b57c4a1904342 FreeSynergy Release <support@freesynergy.net> public key\n",
    );
    assert_eq!(done, Ok(()));
    assert_eq!(bench.as_root().len(), 1);
}

#[test]
fn a_run_never_names_a_key_for_dnf_to_import() {
    let (bench, done) = trusting_run(&format!("{PIN} FreeSynergy\n"));
    assert_eq!(done, Ok(()));
    let args = &bench.as_root()[0].args;
    assert!(args.iter().any(|a| a == "--setopt=*.gpgkey="));
    assert!(args.iter().any(|a| a == "--setopt=*.gpgcheck=1"));
    assert!(args.iter().any(|a| a == "--setopt=localpkg_gpgcheck=1"));
}

#[test]
fn a_pin_must_be_forty_hex_digits() {
    assert!(Fingerprint::parse(PIN).is_some());
    // the contract type takes lower-case digits only: no spaces, no upper case
    assert!(Fingerprint::parse("16A4A3EE563AEF51FCF0C55DED7B57C4A1904342").is_none());
    assert!(Fingerprint::parse("16A4A3EE").is_none());
    assert!(Fingerprint::parse(&PIN.replace('1', "z")).is_none());
}
