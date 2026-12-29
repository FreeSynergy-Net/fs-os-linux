//! Rows of the reader of the dnf repo files: what is read as facts and what is ignored with a notice. The owner a file may have is passed as
//! DATA (`Limits::owner`), so the rows run as a plain user with files the test owns; the production default is root only.
#![cfg(all(
    feature = "sources",
    fs_os_fake,
    any(target_os = "linux", target_os = "android")
))]

use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;

use fs_core_os::Anchor;
use fs_os_linux::repo_sources::{
    Ignored, Limits, UrlKind, read_dnf_sources, read_dnf_sources_with,
};

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn mine() -> Limits {
    Limits::default().owned_by(me())
}

fn put(dir: &Path, name: &str, text: &str) {
    let file = dir.join(name);
    fs::write(&file, text).expect("a file");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("mode");
}

fn folder() -> (tempfile::TempDir, Anchor) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).expect("mode");
    let anchor = Anchor::new(fs::canonicalize(dir.path()).expect("real")).expect("absolute");
    (dir, anchor)
}

fn notices(found: &fs_os_linux::repo_sources::DnfSources) -> Vec<(String, Ignored)> {
    found
        .notices
        .iter()
        .map(|n| (n.file.clone(), n.why))
        .collect()
}

const FEDORA: &str = "# the system\n[fedora]\nname=Fedora $releasever - $basearch\nmetalink=https://mirrors.example/metalink?repo=fedora-$releasever&arch=$basearch\nenabled=1\ngpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-fedora-$releasever-$basearch\n  file:///etc/pki/rpm-gpg/RPM-GPG-KEY-fedora-other\n\n[fedora-debuginfo]\nname=debug\nbaseurl=https://a.example/x\n  https://b.example/x\nenabled=0\n";

#[test]
fn a_repo_file_is_read_as_facts_and_variables_stay_text() {
    let (dir, place) = folder();
    put(dir.path(), "fedora.repo", FEDORA);
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    assert!(found.notices.is_empty(), "{:?}", found.notices);
    assert_eq!(found.repos.len(), 2);
    let main = &found.repos[0];
    assert_eq!(main.id, "fedora");
    assert_eq!(main.name.as_deref(), Some("Fedora $releasever - $basearch"));
    assert_eq!(main.urls.len(), 1);
    assert!(main.urls[0].text.contains("$releasever"), "never expanded");
    assert_eq!(
        main.urls[0].kind,
        UrlKind::Metalink,
        "the option is kept as a word"
    );
    assert!(main.enabled);
    assert_eq!(main.signature_check, Some(true));
    assert_eq!(
        main.keys.len(),
        2,
        "a continuation line is a second key reference"
    );
    let debug = &found.repos[1];
    let texts: Vec<_> = debug.urls.iter().map(|u| u.text.as_str()).collect();
    assert_eq!(texts, ["https://a.example/x", "https://b.example/x"]);
    assert!(debug.urls.iter().all(|u| u.kind == UrlKind::Base));
    assert!(!debug.enabled);
    assert_eq!(debug.signature_check, None, "not said is not on");
}

#[test]
fn a_link_as_a_file_is_not_followed() {
    let (dir, place) = folder();
    put(dir.path(), "real.txt", FEDORA);
    symlink(dir.path().join("real.txt"), dir.path().join("evil.repo")).expect("a link");
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(found.repos, []);
    assert_eq!(notices(&found), [("evil.repo".to_owned(), Ignored::Link)]);
}

#[test]
fn a_file_that_is_too_big_or_a_folder_or_writable_by_others_is_ignored_with_a_notice() {
    let (dir, place) = folder();
    put(dir.path(), "big.repo", &"#x\n".repeat(40_000));
    fs::create_dir(dir.path().join("dir.repo")).expect("a folder");
    put(dir.path(), "open.repo", FEDORA);
    fs::set_permissions(
        dir.path().join("open.repo"),
        fs::Permissions::from_mode(0o666),
    )
    .expect("mode");
    put(dir.path(), "group.repo", FEDORA);
    fs::set_permissions(
        dir.path().join("group.repo"),
        fs::Permissions::from_mode(0o664),
    )
    .expect("mode");
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(found.repos, []);
    let mut got = notices(&found);
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got,
        [
            ("big.repo".to_owned(), Ignored::TooBig),
            ("dir.repo".to_owned(), Ignored::NotARegularFile),
            ("group.repo".to_owned(), Ignored::WritableByOthers),
            ("open.repo".to_owned(), Ignored::WritableByOthers),
        ]
    );
}

#[test]
fn the_default_wants_root_so_a_folder_this_user_owns_is_refused_whole() {
    let (dir, place) = folder();
    put(dir.path(), "mine.repo", FEDORA);
    // the production default: root only, so a file this user owns is a notice (skipped when this test runs as root)
    if me() != 0 {
        let found = read_dnf_sources(&place);
        // the folder is the user's own too: refused as a whole, nothing is read (a root file in a folder that is not root's is no root file)
        assert!(found.is_err());
    }
    let found = read_dnf_sources_with(&place, Limits::default().owned_by(me().wrapping_add(1)));
    // the folder levels are the user's, the allowed owner is somebody else: the folder is refused, never read
    if me() != 0 {
        assert!(found.is_err());
    }
}

#[test]
fn a_folder_writable_by_others_or_behind_a_link_is_never_read() {
    let (dir, place) = folder();
    put(dir.path(), "fedora.repo", FEDORA);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o777)).expect("mode");
    assert!(read_dnf_sources_with(&place, mine()).is_err());
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).expect("mode");
    let outer = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let link = outer.path().join("via-link");
    symlink(dir.path(), &link).expect("a link");
    let behind = Anchor::new(
        fs::canonicalize(outer.path())
            .expect("real")
            .join("via-link"),
    )
    .expect("absolute");
    assert!(read_dnf_sources_with(&behind, mine()).is_err());
}

#[test]
fn bad_input_is_a_notice_and_the_rest_still_reads() {
    let (dir, place) = folder();
    put(
        dir.path(),
        "a.repo",
        "orphan=1\n[ok]\nname=fine\nbaseurl=https://x.example/$(touch /x)\nname2 no equals\nevil=a\u{7}b\n[bad name!]\nenabled=1\n[ok]\nname=twice\n",
    );
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(found.repos.len(), 1, "{:?}", found.repos);
    let ok = &found.repos[0];
    assert_eq!(ok.name.as_deref(), Some("fine"), "the first section wins");
    let texts: Vec<_> = ok.urls.iter().map(|u| u.text.as_str()).collect();
    assert_eq!(
        texts,
        ["https://x.example/$(touch", "/x)"],
        "hostile text stays plain text, split as words, nothing runs"
    );
    let why: Vec<_> = found.notices.iter().map(|n| n.why).collect();
    assert!(why.contains(&Ignored::BadLine));
    assert!(why.contains(&Ignored::BadSectionName));
    assert!(why.contains(&Ignored::DuplicateSection));
}

#[test]
fn more_files_than_the_limit_are_one_notice_and_non_repo_names_are_not_read() {
    let (dir, place) = folder();
    for n in 0..4 {
        put(
            dir.path(),
            &format!("f{n}.repo"),
            &format!("[r{n}]\nname=x\n"),
        );
    }
    put(dir.path(), "notes.txt", "[x]\n");
    put(dir.path(), ".hidden.repo", "[h]\n");
    let mut two = mine();
    two.max_files = 2;
    let found = read_dnf_sources_with(&place, two).expect("read");
    assert_eq!(found.repos.len(), 2);
    assert_eq!(
        notices(&found),
        [("f2.repo".to_owned(), Ignored::TooManyFiles)]
    );
}

#[test]
fn the_change_key_is_stable_and_changes_with_the_facts_a_watch_cares_about() {
    let (dir, place) = folder();
    put(dir.path(), "fedora.repo", FEDORA);
    let first = read_dnf_sources_with(&place, mine()).expect("read");
    let again = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(first.repos[0].change_key(), again.repos[0].change_key());
    put(
        dir.path(),
        "fedora.repo",
        &FEDORA.replace("enabled=1", "enabled=0"),
    );
    let changed = read_dnf_sources_with(&place, mine()).expect("read");
    assert_ne!(first.repos[0].change_key(), changed.repos[0].change_key());
    // a url that differs only by a secret is no change, and the key text carries none
    put(
        dir.path(),
        "fedora.repo",
        "[s]\nbaseurl=https://anna:one@x.example/os\n",
    );
    let a = read_dnf_sources_with(&place, mine()).expect("read");
    put(
        dir.path(),
        "fedora.repo",
        "[s]\nbaseurl=https://anna:two@x.example/os\n",
    );
    let b = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(a.repos[0].change_key(), b.repos[0].change_key());
    assert!(!a.repos[0].change_key().contains("anna"));
}

#[test]
fn a_repo_name_that_is_not_utf8_is_a_notice_and_never_skipped_silently() {
    use std::os::unix::ffi::OsStrExt as _;
    let (dir, place) = folder();
    put(dir.path(), "good.repo", "[g]\nbaseurl=https://a.example/\n");
    let odd = dir
        .path()
        .join(std::ffi::OsStr::from_bytes(b"caf\xe9.repo"));
    fs::write(&odd, "[odd]\nbaseurl=https://b.example/\n").expect("a file");
    fs::set_permissions(&odd, fs::Permissions::from_mode(0o644)).expect("mode");
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    assert_eq!(found.repos.len(), 1, "only the readable name is read");
    assert_eq!(
        notices(&found),
        [("caf\u{fffd}.repo".to_owned(), Ignored::NameNotUtf8)]
    );
}

#[test]
fn a_proxy_with_a_password_is_held_redacted_and_the_repo_is_marked() {
    let (dir, place) = folder();
    put(
        dir.path(),
        "p.repo",
        "[p]\nbaseurl=https://a.example/\nproxy=http://anna:hunter2@proxy.example:3128\n",
    );
    let found = read_dnf_sources_with(&place, mine()).expect("read");
    let repo = &found.repos[0];
    assert!(repo.has_credentials);
    assert_eq!(
        repo.other,
        [("proxy".to_owned(), "http://proxy.example:3128".to_owned())]
    );
    assert!(!format!("{found:?}").contains("hunter2"));
}
