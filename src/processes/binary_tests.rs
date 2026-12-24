//! Rows of the matching of a process file against the files of a package (the old file of an updated package still counts).
//!
//! Pattern: Specification rows.

use super::matches_files;

use std::os::unix::ffi::OsStringExt as _;

#[test]
fn a_process_on_the_old_file_of_an_updated_package_still_counts() {
    let files = vec![std::path::PathBuf::from("/usr/bin/x")];
    assert!(matches_files(std::path::Path::new("/usr/bin/x"), &files));
    assert!(
        matches_files(std::path::Path::new("/usr/bin/x (deleted)"), &files),
        "the old file of an update"
    );
    assert!(!matches_files(
        std::path::Path::new("/usr/bin/y (deleted)"),
        &files
    ));
    // a path that is not UTF-8 is compared as it is
    let odd = std::path::PathBuf::from(std::ffi::OsString::from_vec(b"/usr/bin/\xff".to_vec()));
    assert!(matches_files(&odd, std::slice::from_ref(&odd)));
}

use std::fs;
use std::io::Write as _;

use super::require_binary;

#[test]
fn a_binary_passes_and_a_script_or_an_empty_file_does_not() {
    let elf = fs::File::open("/usr/bin/true").expect("a real binary");
    assert!(require_binary(&elf).is_ok());
    let mut script = tempfile::tempfile().expect("a file");
    script.write_all(b"#!/bin/sh\necho hi\n").expect("write");
    assert!(require_binary(&script).is_err(), "a #! script never starts");
    let empty = tempfile::tempfile().expect("a file");
    assert!(require_binary(&empty).is_err());
}
