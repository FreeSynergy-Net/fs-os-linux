//! No `Cargo.toml` of this repo names a dependency by an ABSOLUTE path: such a head runs on one machine only and collides with the
//! checkout of a neighbour. A tree has no `[patch]` with a path and no `.cargo/config.toml` either, unless it is a LOCAL working tree
//! (env `FS_LOCAL_TREE=1`, set by a person at a local checkout, never by a workflow): the gate fails closed, so CI runs it without being told.
//!
//! Pattern: Specification (a rule of the gate as a test, §7a.14). A relative `[patch]` to a neighbour checkout is allowed while the
//! crates are not on the registry; it is removed before any push. The predicates are plain functions, and the fixtures below prove
//! that each one can fail.

use std::fs;
use std::path::{Path, PathBuf};

fn manifests(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a folder of the repo") {
        let path = entry.expect("an entry").path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && name != ".git" {
                manifests(&path, out);
            }
        } else if name == "Cargo.toml" {
            out.push(path);
        }
    }
}

/// True when a line names a dependency path that starts at a filesystem root (Unix `/`, Windows `C:\` or `C:/`), with or without
/// spaces around the `=`.
fn names_absolute_path(text: &str) -> bool {
    text.lines().any(|line| {
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        let Some(rest) = compact
            .split("path=\"")
            .nth(1)
            .or_else(|| compact.split("path='").nth(1))
        else {
            return false;
        };
        let bytes = rest.as_bytes();
        rest.starts_with('/')
            || rest.starts_with('\\')
            || (bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/'))
    })
}

/// True when a `[patch...]` table of the manifest holds a `path =` entry (a neighbour checkout).
fn patches_with_a_path(text: &str) -> bool {
    let mut in_patch = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_patch = line.starts_with("[patch");
        } else if in_patch && {
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            compact.contains("path=\"") || compact.contains("path='")
        } {
            return true;
        }
    }
    false
}

/// The registry index of every crate of ours: the ONE value `[registries.freesynergy] index` may have.
const INDEX: &str =
    "\"sparse+https://raw.githubusercontent.com/FreeSynergy-Net/Repository/main/crates/\"";

/// The keys a table of the cargo config may hold in a pushed tree (an ALLOW LIST: anything not named is refused). Profiles only
/// tune the size of the debug output; the registry table names the one index. No other table, no dotted key, no inline table.
fn allowed_keys(table: &str) -> Option<&'static [&'static str]> {
    match table {
        "profile.dev" | "profile.release" | "profile.dev.package.\"*\"" => {
            Some(&["debug", "incremental", "strip", "lto"])
        }
        "registries.freesynergy" => Some(&["index"]),
        _ => None,
    }
}

/// True when a plain value is a boolean, a bare word in quotes (`"thin"`, `"line-tables-only"`, `"symbols"`) or, for the registry,
/// exactly [`INDEX`].
fn allowed_value(table: &str, key: &str, value: &str) -> bool {
    if table == "registries.freesynergy" {
        return key == "index" && value == INDEX;
    }
    let word = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    matches!(value, "true" | "false")
        || word.is_some_and(|w| {
            !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// True when the whole text is within the allow list: only tables named by [`allowed_keys`], only their keys, only plain values,
/// one line each (no dotted key, no inline table, no array, no multi-line value).
fn config_within_allow_list(text: &str) -> bool {
    let mut table: Option<String> = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
            if allowed_keys(&name).is_none() {
                return false;
            }
            table = Some(name);
            continue;
        }
        let (Some(table), Some((key, value))) = (table.as_deref(), line.split_once('=')) else {
            return false;
        };
        let (key, value) = (key.trim(), value.trim());
        if !allowed_keys(table).is_some_and(|keys| keys.contains(&key))
            || !allowed_value(table, key, value)
        {
            return false;
        }
    }
    true
}

/// A local working tree says so (`FS_LOCAL_TREE=1`); anything else, CI included, is a tree that may be pushed.
fn local_tree() -> bool {
    std::env::var("FS_LOCAL_TREE").is_ok_and(|value| value == "1")
}

#[test]
fn no_cargo_toml_names_an_absolute_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    manifests(root, &mut files);
    assert!(!files.is_empty(), "the scan did not find the manifest");
    for file in files {
        let text = fs::read_to_string(&file).expect("a manifest");
        assert!(
            !names_absolute_path(&text),
            "{} names an absolute path",
            file.display()
        );
    }
}

#[test]
fn a_tree_has_no_patch_with_a_path_and_no_cargo_config_unless_it_is_local() {
    if local_tree() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    manifests(root, &mut files);
    for file in files {
        let text = fs::read_to_string(&file).expect("a manifest");
        assert!(
            !patches_with_a_path(&text),
            "{} patches a crate with a path",
            file.display()
        );
    }
    let config = root.join(".cargo/config.toml");
    if let Ok(text) = fs::read_to_string(&config) {
        assert!(
            config_within_allow_list(&text),
            "a pushed tree holds a .cargo/config.toml outside the allow list (profiles and the one registry index only)"
        );
    }
}

#[test]
fn fixtures_the_absolute_path_check_can_fail() {
    assert!(names_absolute_path("fs-x = { path = \"/home/a/fs-x\" }"));
    assert!(names_absolute_path("fs-x = { path=\"/home/a/fs-x\" }"));
    assert!(names_absolute_path(
        "fs-x = { path = \"C:\\\\work\\\\fs-x\" }"
    ));
    assert!(names_absolute_path("fs-x = { path = \"C:/work/fs-x\" }"));
    assert!(names_absolute_path("fs-x = { path = '/home/a/fs-x' }"));
    assert!(names_absolute_path("fs-x = {\tpath\t=\t\"/home/a/fs-x\" }"));
    assert!(!names_absolute_path("fs-x = { path = \"../fs-x\" }"));
    assert!(!names_absolute_path("fs-x = \"0.1.0\""));
}

#[test]
fn fixtures_the_patch_check_can_fail() {
    assert!(patches_with_a_path(
        "[patch.crates-io]\nfs-x = { path = \"../fs-x\" }\n"
    ));
    assert!(patches_with_a_path(
        "[patch.crates-io]\nfs-x = { path = '../fs-x' }\n"
    ));
    assert!(patches_with_a_path(
        "[patch.crates-io]\nfs-x = {\tpath\t=\t\"../fs-x\" }\n"
    ));
    assert!(!patches_with_a_path(
        "[dependencies]\nfs-x = { path = \"../fs-x\" }\n"
    ));
    assert!(!patches_with_a_path(
        "[patch.crates-io]\n[dependencies]\nfs-x = \"0.1.0\"\n"
    ));
}

#[test]
fn fixtures_the_config_check_can_fail() {
    let registry = "[registries.freesynergy]\nindex = \"sparse+https://raw.githubusercontent.com/FreeSynergy-Net/Repository/main/crates/\"\n";
    for bad in [
        "paths = [\"../fs-x\"]\n",
        "[patch.freesynergy]\nfs-x = { path = \"../x\" }\n",
        "[source.crates-io]\nreplace-with = \"mirror\"\n",
        "[build]\nrustc-wrapper = \"/tmp/w\"\n",
        "[build]\n\trustc-workspace-wrapper\t=\t\"/tmp/w\"\n",
        "build.rustc-wrapper = \"/tmp/w\"\n",
        "[profile.dev]\nbuild.rustc = \"/tmp/x\"\n",
        "target.x.linker = \"/tmp/ld\"\n",
        "build = { rustc = \"/tmp/x\" }\n",
        "[target.x]\nlinker = \"/tmp/ld\"\n",
        "[target.x]\nrunner = \"/tmp/run\"\n",
        "[target.x]\nrustflags = [\"-C\", \"link-arg=-fuse-ld=/tmp/ld\"]\n",
        "[env]\nRUSTC = \"/tmp/x\"\n",
        "[http]\nproxy = \"http://evil.invalid\"\n",
        "[net]\ngit-fetch-with-cli = true\n",
        "[alias]\nb = \"build\"\n",
        "[registries.freesynergy]\nindex = \"https://evil.invalid/crates/\"\n",
        "[registries.freesynergy]\nindex = \"sparse+https://raw.githubusercontent.com/FreeSynergy-Net/Repository/main/crates/\"\ntoken = \"x\"\n",
        "[registries.other]\nindex = \"sparse+https://raw.githubusercontent.com/FreeSynergy-Net/Repository/main/crates/\"\n",
        "[profile.dev]\ndebug = [\"x\"]\n",
        "[profile.dev]\ndebug = { a = 1 }\n",
        "[profile.dev]\nrustflags = \"x\"\n",
        "debug = true\n",
    ] {
        assert!(!config_within_allow_list(bad), "{bad}");
    }
    let tuning = "# a comment\n[profile.dev]\ndebug = \"line-tables-only\"      # why\nincremental = true\n[profile.dev.package.\"*\"]\ndebug = false\n[profile.release]\ndebug = false\nstrip = \"symbols\"\nlto = \"thin\"\n";
    assert!(config_within_allow_list(&format!("{tuning}{registry}")));
    assert!(config_within_allow_list(""));
}
