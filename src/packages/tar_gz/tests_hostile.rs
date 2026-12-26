//! Pattern: Test Double - what the DISK shows after a hostile archive went through the install: nothing outside the tree, no link, no
//! bit the archive chose. The judgment of the archive alone (bounds, names, links) is the tests of `fs-format-targz`.
#![cfg(unix)] // symbolic links, modes and processes of Unix: Windows port open

use std::fs;

use fs_module_packages_system::Version;

use super::test_kit::{put, raw_tar, root_in};

const V1: Version = Version::new(1, 0, 0);

#[test]
fn archive_cannot_escape_its_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let mut raw = Vec::new();
    {
        let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
        let mut b = tar::Builder::new(enc);
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        // write the name bytes directly, the builder API refuses `..`
        h.as_old_mut().name[..11].copy_from_slice(b"../escaped\0");
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
        b.into_inner().unwrap().finish().unwrap();
    }
    let e = put(&root, "tasks", V1, &raw).unwrap_err();
    assert!(e.contains("leaves its directory"), "{e}");
    assert!(!root.join("packages/tasks/escaped").exists());
    assert!(!root.join("packages/escaped").exists());
}

#[test]
fn symlink_and_hard_link_entries_are_refused() {
    for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let bytes = raw_tar(&[
            ("lnk", kind, outside.to_str().unwrap(), b""),
            ("lnk/pwned", tar::EntryType::Regular, "", b"x"),
        ]);
        let e = put(&root_in(tmp.path()), "tasks", V1, &bytes).unwrap_err();
        assert!(e.contains("link or special entry"), "{e}");
        assert!(!outside.join("pwned").exists());
    }
}

/// An archive whose entries say `size` in a PAX record, with a header field of 0 and no data behind.
fn pax_sized(size: u64) -> Vec<u8> {
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let text = size.to_string();
    b.append_pax_extensions([("size", text.as_bytes())])
        .unwrap();
    let mut h = tar::Header::new_ustar();
    h.set_size(0);
    h.set_mode(0o644);
    h.set_cksum();
    b.append_data(&mut h, "big", std::io::empty()).unwrap();
    b.into_inner().unwrap().finish().unwrap();
    raw
}

#[test]
fn a_pax_record_cannot_hide_the_size_from_the_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    // 5 GiB claimed only in the PAX record: refused by the limit, before anything is read or written for it
    let e = put(&root, "tasks", V1, &pax_sized(5 << 30)).unwrap_err();
    assert!(e.contains("larger than allowed"), "{e}");
    assert!(!root.join("packages/tasks/1.0.0").exists());
}

#[test]
#[cfg(unix)]
fn a_setuid_bit_of_the_archive_is_not_taken_over() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let mut h = tar::Header::new_gnu();
    h.set_size(1);
    h.set_mode(0o4755);
    h.set_cksum();
    b.append_data(&mut h, "bin/x", &b"x"[..]).unwrap();
    b.into_inner().unwrap().finish().unwrap();
    put(&root, "tasks", V1, &raw).unwrap();
    let mode = fs::metadata(root.join("current/tasks/bin/x"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7000, 0);
}

#[test]
#[cfg(unix)]
fn archive_made_with_tar_dot_is_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    let bytes = raw_tar(&[
        ("./", tar::EntryType::Directory, "", b""),
        ("./bin/x", tar::EntryType::Regular, "", b"x"),
    ]);
    let root = root_in(tmp.path());
    put(&root, "tasks", V1, &bytes).unwrap();
    assert!(root.join("current/tasks/bin/x").exists());
}

#[test]
#[cfg(unix)]
fn the_folder_modes_of_the_archive_are_not_taken_so_a_failed_install_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = root_in(tmp.path());
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    // a locked folder with a file in it, then an entry that fails the install
    for (name, kind) in [
        ("locked/", tar::EntryType::Directory),
        ("locked/file", tar::EntryType::Regular),
        ("link", tar::EntryType::Symlink),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.set_size(0);
        h.set_mode(0);
        if kind == tar::EntryType::Symlink {
            h.set_link_name("x").unwrap();
        }
        h.set_cksum();
        b.append_data(&mut h, name, std::io::empty()).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap();
    let e = put(&root, "tasks", V1, &raw).unwrap_err();
    assert!(e.contains("link or special entry"), "{e}");
    assert_eq!(
        fs::read_dir(root.join("packages/tasks")).unwrap().count(),
        0
    );
}
