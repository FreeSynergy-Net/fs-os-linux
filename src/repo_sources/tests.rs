//! Rows of the dnf repo reader that need its private parts (the redaction and the parser).
//!
//! Pattern: Specification rows.

use super::facts::{DnfRepo, DnfSources, SourceUrl, UrlKind};
use super::parse::parse;
use super::read::same_folder;
use super::redact::redacted_words;
use rustix::fs::{Mode, OFlags};

#[test]
fn a_secret_in_a_url_is_never_in_the_debug_text() {
    let repo = DnfRepo {
        urls: [
            "https://anna:secret@mirror.example/os?x=1",
            "https://plain.example/os",
            "file:///srv/local",
        ]
        .into_iter()
        .map(|text| SourceUrl {
            kind: UrlKind::Base,
            text: text.to_owned(),
        })
        .collect(),
        ..DnfRepo::default()
    };
    let text = format!("{repo:?}");
    assert!(!text.contains("secret") && !text.contains("anna"), "{text}");
    assert!(text.contains("https://mirror.example/os?x=1"), "{text}");
    assert!(text.contains("https://plain.example/os"), "{text}");
    assert_eq!(
        repo.urls[0].text, "https://anna:secret@mirror.example/os?x=1",
        "the fact itself is kept"
    );
}

#[test]
fn a_credential_key_is_a_fact_and_its_value_is_never_held() {
    let mut found = DnfSources::default();
    parse(
        "a.repo",
        "[r]\nbaseurl=https://x.example/\nusername=anna\npassword=hunter2\nproxy_password=p\nfoo=bar\n",
        &mut found,
    );
    let repo = &found.repos[0];
    assert!(repo.has_credentials);
    assert_eq!(repo.other, [("foo".to_owned(), "bar".to_owned())]);
    let text = format!("{repo:?}");
    assert!(
        !text.contains("hunter2") && !text.contains("anna"),
        "{text}"
    );
}

#[test]
fn a_credential_in_any_other_value_is_held_redacted_and_marks_the_repo() {
    let mut found = DnfSources::default();
    parse(
        "a.repo",
        "[r]\nbaseurl=https://x.example/\nproxy=http://anna:hunter2@proxy.example:3128\nfoo=a@b.example\n",
        &mut found,
    );
    let repo = &found.repos[0];
    assert!(repo.has_credentials);
    assert_eq!(
        repo.other,
        [
            ("proxy".to_owned(), "http://proxy.example:3128".to_owned()),
            ("foo".to_owned(), "a@b.example".to_owned())
        ]
    );
    let text = format!("{repo:?}");
    assert!(
        !text.contains("hunter2") && !text.contains("anna"),
        "{text}"
    );
}

#[test]
fn a_password_with_a_comma_fails_closed() {
    let mut found = DnfSources::default();
    parse(
        "a.repo",
        "[r]\nbaseurl=https://x.example/\nproxy=http://u:pa,ss@host:3128\n",
        &mut found,
    );
    let repo = &found.repos[0];
    assert!(repo.has_credentials);
    assert_eq!(repo.other, [("proxy".to_owned(), "[redacted]".to_owned())]);
    assert!(!format!("{repo:?}").contains("pa,ss"));
}

#[test]
fn a_url_with_a_comma_in_the_password_is_held_whole_as_redacted() {
    let mut found = DnfSources::default();
    parse(
        "a.repo",
        "[r]\nbaseurl=http://u:pa,ss@host/\nmetalink=https://ok.example/m\nproxy=u:p@host:3128\n",
        &mut found,
    );
    let repo = &found.repos[0];
    assert!(repo.has_credentials);
    assert_eq!(repo.urls[0].text, "[redacted]");
    assert_eq!(repo.urls[1].text, "https://ok.example/m");
    assert_eq!(repo.other, [("proxy".to_owned(), "[redacted]".to_owned())]);
    let seen = format!("{repo:?} {}", repo.change_key());
    assert!(
        !seen.contains("pa,ss") && !seen.contains("u:p") && !seen.contains("ss@"),
        "{seen}"
    );
}

#[test]
fn a_comma_list_of_urls_is_redacted_word_by_word() {
    assert_eq!(
        redacted_words("http://a:p@x.example/a,http://b:q@y.example/b c"),
        "http://x.example/a,http://y.example/b c"
    );
}

#[test]
fn the_folder_that_was_opened_must_be_the_folder_that_was_walked() {
    let folder = rustix::fs::open(
        "/usr/bin",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .expect("a folder");
    let meta = rustix::fs::fstat(&folder).expect("facts");
    let own = (meta.st_dev, meta.st_ino);
    assert!(same_folder(own, &folder).is_ok());
    assert!(
        same_folder((own.0, own.1 + 1), &folder).is_err(),
        "a swapped folder"
    );
}
