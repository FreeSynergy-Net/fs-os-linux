//! Rows of the program `fs-install-helper`: with no verifier linked yet it refuses every start with one equal word and a failure exit code,
//! and it does nothing on the way (a start that is not a plan id never reads anything of a person).

#![cfg(all(feature = "helper", any(target_os = "linux", target_os = "android")))]

use std::process::Command;

fn run(args: &[&str], pkexec_uid: Option<&str>) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fs-install-helper"));
    command.args(args).env_remove("PKEXEC_UID");
    if let Some(uid) = pkexec_uid {
        command.env("PKEXEC_UID", uid);
    }
    let output = command.output().expect("the program starts");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

const ID: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[test]
fn a_start_without_a_person_or_with_a_bad_argument_is_refused() {
    for (args, uid) in [
        (vec![ID], None),
        (vec![ID], Some("0")),
        (vec![ID], Some("not-a-number")),
        (vec![], Some("1000")),
        (vec!["--help"], Some("1000")),
        (vec![ID, "extra"], Some("1000")),
        (vec!["../../etc/passwd"], Some("1000")),
    ] {
        let (ok, stderr) = run(&args, uid);
        assert!(!ok, "{args:?} {uid:?}");
        assert!(
            stderr.starts_with("fs-install-helper: refused ("),
            "{stderr}"
        );
    }
}

#[test]
fn a_well_formed_start_is_refused_while_no_verifier_is_linked() {
    let (ok, stderr) = run(&[ID], Some("1000"));
    assert!(!ok);
    assert!(
        stderr.starts_with("fs-install-helper: refused ("),
        "{stderr}"
    );
}
