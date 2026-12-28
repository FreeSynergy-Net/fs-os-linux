//! The test kit of fs-core-os (behind the cfg `fs_core_os_fake`) is named only by test files: no other file under `src/` may name it.

use std::fs;
use std::path::Path;

const FORBIDDEN: [&str; 2] = ["fs_core_os::kit", "made_up_for_kit"];

/// A braced import (`use fs_core_os::{kit::X}`) names the kit without the whole path on one word.
fn names(line: &str, word: &str) -> bool {
    line.contains(word)
        || (word == "fs_core_os::kit" && line.contains("fs_core_os::{") && line.contains("kit"))
}

fn is_test_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    name.starts_with("test_") || name.starts_with("tests")
}

fn visit(dir: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("a readable folder of the sources") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            visit(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !is_test_file(&path) {
            let text = fs::read_to_string(&path).expect("a readable source file");
            for word in FORBIDDEN {
                if text
                    .lines()
                    .any(|line| !line.trim_start().starts_with("//") && names(line, word))
                {
                    found.push(format!("{} names {word}", path.display()));
                }
            }
        }
    }
}

#[test]
fn no_source_file_outside_the_test_files_names_the_kit() {
    let mut found = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "the kit is named outside the test files: {found:?}"
    );
}
