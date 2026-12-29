//! Pattern: Adapter - the real `rpm` and `dnf` of a Fedora container behind the commander (rootless podman). Ignored by default: it needs
//! `podman`, the image `registry.fedoraproject.org/fedora:latest` and the network once (the setup installs rpm-build and gnupg).
//! Run: `cargo test -p fs-os-linux --features rpm tests_origin_real -- --ignored`. Every question of the object is one `podman run --rm <image> <program> <args>`:
//! an argument vector, no shell, `LC_ALL=C` as the real commander sets it. The image is committed once and removed at the end.
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_lib_system_program::{Commander, Ended, NotStarted};
use fs_os_contract::RootNode;
use fs_os_contract::{Fingerprint, Origin, PackageSystem};

use crate::packages::rpm::Rpm;

const IMAGE: &str = "registry.fedoraproject.org/fedora:latest";
const SETUP: &str = include_str!("real_rpm_setup.sh");

struct Container(String);

impl Commander for Container {
    fn run(&self, program: &str, args: &[&str]) -> Result<Ended, NotStarted> {
        let out = Command::new("podman")
            .args(["run", "--rm", "-e", "LC_ALL=C", &self.0, program])
            .args(args)
            .output()
            .map_err(|e| NotStarted(e.to_string()))?;
        Ok(Ended::new(
            out.status.code(),
            &String::from_utf8_lossy(&out.stdout),
            &String::from_utf8_lossy(&out.stderr),
        ))
    }
}

fn podman(args: &[&str]) -> Ended {
    Container::run_plain(args)
}

impl Container {
    fn run_plain(args: &[&str]) -> Ended {
        let out = Command::new("podman")
            .args(args)
            .output()
            .expect("podman starts");
        Ended::new(
            out.status.code(),
            &String::from_utf8_lossy(&out.stdout),
            &String::from_utf8_lossy(&out.stderr),
        )
    }
}

/// The image with the three installed test packages, built by piping the setup script into `bash` of a fresh container.
fn build(tag: &str) {
    let name = format!("{}-setup", tag.replace('/', "-"));
    let mut child = Command::new("podman")
        .args(["run", "--name", &name, "-i", IMAGE, "bash"])
        .stdin(Stdio::piped())
        .spawn()
        .expect("podman starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(SETUP.as_bytes())
        .unwrap();
    assert!(
        child.wait().unwrap().success(),
        "the setup of the container failed"
    );
    assert_eq!(podman(&["commit", &name, tag]).code, Some(0));
    podman(&["rm", &name]);
}

fn fingerprint(tag: &str, file: &str) -> Fingerprint {
    let said = podman(&["run", "--rm", tag, "cat", file]);
    Fingerprint::parse(&said.out.trim().to_ascii_lowercase()).expect("a fingerprint")
}

fn origin(object: &Rpm, record: &str) -> Origin {
    let name = PackageName::parse(record).expect("a package name");
    object.origin(&name).expect("answered")
}

#[test]
#[ignore = "needs rootless podman, the Fedora image and the network"]
fn the_real_rpm_names_the_signer_of_a_signed_package_and_nothing_for_an_unsigned_one() {
    let tag = format!("localhost/fsorigin-{}", std::process::id());
    build(&tag);
    let tmp = tempfile::tempdir().unwrap();
    let object = Rpm::with_commander(
        tmp.path(),
        Arc::new(RootNode),
        Box::new(Container(tag.clone())),
    );
    let (rsa, eddsa) = (fingerprint(&tag, "/fp-rsa"), fingerprint(&tag, "/fp-eddsa"));
    let (signed, other, unsigned, bash) = (
        origin(&object, "fsrsa"),
        origin(&object, "fseddsa"),
        origin(&object, "fsunsigned"),
        origin(&object, "bash"),
    );
    eprintln!("rsa {signed:?}\neddsa {other:?}\nunsigned {unsigned:?}\nbash {bash:?}");
    podman(&["rmi", "-f", &tag]);
    assert!(signed.signed_by(&rsa) && !signed.signed_by(&eddsa));
    assert!(other.signed_by(&eddsa) && !other.signed_by(&rsa));
    assert_eq!(unsigned, Origin::Unknown);
    // a package of the distribution: signed by a key that is not ours, the repository only a hint
    assert!(matches!(bash, Origin::Known { .. }) && !bash.signed_by(&rsa));
}
