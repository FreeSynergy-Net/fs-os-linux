//! Rows that `screen` is off by default and that its heavy dependencies are reachable only through it: Cargo.toml read as data, and `cargo tree` on the crate
//! with default features (no screen crate in the tree) and with `--features screen` (they are there). The tree rows skip when cargo cannot resolve offline.

use std::process::Command;

const SCREEN_CRATES: [&str; 4] = ["ashpd", "xcap", "pipewire", "x11"];

fn manifest() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap()
}

fn feature_line(name: &str) -> String {
    manifest()
        .lines()
        .find(|l| l.starts_with(&format!("{name} = [")))
        .unwrap_or_else(|| panic!("feature {name}"))
        .to_owned()
}

#[test]
fn screen_is_not_a_default_feature_and_no_other_feature_pulls_it() {
    let text = manifest();
    assert!(
        !text.lines().any(|l| l.starts_with("default")),
        "this crate has no default feature set at all"
    );
    for name in [
        "link",
        "privilege",
        "processes",
        "places",
        "sources",
        "rpm",
        "family",
        "fake",
    ] {
        let line = feature_line(name);
        for heavy in [
            "dep:ashpd",
            "dep:xcap",
            "dep:png",
            "dep:futures-lite",
            "\"screen\"",
        ] {
            assert!(
                !line.contains(heavy),
                "{name} must not reach screen: {line}"
            );
        }
    }
}

#[test]
fn the_heavy_dependencies_are_optional_and_named_only_by_screen() {
    let text = manifest();
    for krate in ["ashpd", "xcap"] {
        let line = text
            .lines()
            .find(|l| l.starts_with(&format!("{krate} = ")))
            .expect("dependency line");
        assert!(line.contains("optional = true"), "{krate}: {line}");
        let users: Vec<&str> = text
            .lines()
            .filter(|l| l.contains(&format!("dep:{krate}")))
            .collect();
        assert_eq!(users.len(), 1, "{krate}: {users:?}");
        assert!(users[0].starts_with("screen = ["), "{krate}: {users:?}");
    }
}

fn tree(features: &[&str]) -> Option<String> {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.args([
        "tree",
        "--offline",
        "--locked",
        "--prefix",
        "none",
        "--edges",
        "normal,build",
        "--manifest-path",
    ]);
    command.arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    command.args(features);
    let out = command.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn has_crate(tree: &str, name: &str) -> bool {
    tree.lines().any(|l| {
        l.split(' ')
            .next()
            .is_some_and(|c| c == name || (name == "x11" && c.starts_with("x11")))
    })
}

#[test]
fn the_default_tree_holds_no_screen_crate_and_the_screen_tree_does() {
    let (Some(plain), Some(with)) = (tree(&[]), tree(&["--features", "screen"])) else {
        eprintln!("skipped: cargo cannot resolve the tree offline here");
        return;
    };
    for name in SCREEN_CRATES {
        assert!(!has_crate(&plain, name), "{name} is in the default tree");
    }
    assert!(
        has_crate(&with, "ashpd") && has_crate(&with, "xcap"),
        "screen must bring them"
    );
}
