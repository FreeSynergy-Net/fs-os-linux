//! Pattern: none (test). The owner check of the launch cannot be shown by a file of another user (no right to make one), so the
//! check takes the owner as a value and the row names a user that is not the owner of the file.
//! Written with AI help (Claude Sonnet 5.5).

use std::fs;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

use super::{candidate, safe};
use crate::packages::tar_gz::manifest::FileRecord;

fn entry(path: &str, mode: u32) -> FileRecord {
    FileRecord {
        path: path.to_owned(),
        hash: String::new(),
        size: 0,
        mode,
    }
}

#[test]
fn only_the_owner_the_check_names_may_own_the_program() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("prog");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let me = fs::metadata(&file).unwrap().uid();
    assert!(safe(tmp.path(), "prog", &file, me));
    assert!(!safe(tmp.path(), "prog", &file, me + 1));
}

#[test]
fn the_candidate_is_the_named_one_or_the_only_runnable_one_in_bin() {
    let files = [entry("bin/a", 0o755), entry("bin/tasks", 0o755)];
    assert_eq!(candidate("tasks", &files), Some("bin/tasks"));
    assert_eq!(candidate("other", &files), None);
    let one = [
        entry("bin/a", 0o755),
        entry("lib/b", 0o755),
        entry("bin/c", 0o644),
    ];
    assert_eq!(candidate("tasks", &one), Some("bin/a"));
    let deep = [entry("bin/sub/a", 0o755), entry("run", 0o755)];
    assert_eq!(candidate("tasks", &deep), None);
}
