//! Rows of the header reader: a minimal package file built in the test, then one malformed change per row.
//!
//! Pattern: Table of rows (one valid file, one broken thing per row).

use super::rpm_header::{HeaderError, MAX_INDEX_ENTRIES, MAX_STORE_BYTES, read_identity};

/// One header: the index entries (tag, type, offset, count) and the store.
fn header(entries: &[(u32, u32, u32, u32)], store: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x8E, 0xAD, 0xE8, 0x01, 0, 0, 0, 0];
    bytes.extend(u32::try_from(entries.len()).expect("count").to_be_bytes());
    bytes.extend(u32::try_from(store.len()).expect("store").to_be_bytes());
    for (tag, kind, offset, count) in entries {
        for word in [tag, kind, offset, count] {
            bytes.extend(word.to_be_bytes());
        }
    }
    bytes.extend(store);
    bytes
}

/// The main header of the four string tags with the given values, one string each, in this order of the store.
fn main_header(name: &str, version: &str, release: &str, arch: &str) -> Vec<u8> {
    let mut store = Vec::new();
    let mut entries = Vec::new();
    for (tag, value) in [(1000, name), (1001, version), (1002, release), (1022, arch)] {
        entries.push((tag, 6, u32::try_from(store.len()).expect("offset"), 1));
        store.extend(value.as_bytes());
        store.push(0);
    }
    header(&entries, &store)
}

/// A whole package file (the lead, a signature header of one binary tag, its padding, the main header).
pub(super) fn minimal_rpm(name: &str, version: &str, release: &str, arch: &str) -> Vec<u8> {
    file_of(&main_header(name, version, release, arch))
}

fn file_of(main: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xED, 0xAB, 0xEE, 0xDB];
    bytes.resize(96, 0);
    // one entry (tag 1000 of the signature header: size, type INT32) of 4 bytes of store: 16 + 4 = 20, padded by 4 to 24
    bytes.extend(header(&[(1000, 4, 0, 1)], &[0, 0, 0, 7]));
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(main);
    bytes
}

fn identity_of(bytes: &[u8]) -> Result<super::rpm_header::RpmIdentity, HeaderError> {
    read_identity(bytes)
}

#[test]
fn a_valid_file_gives_its_identity() {
    let bytes = minimal_rpm("htop", "3.3.0", "1.fc43", "x86_64");
    let identity = identity_of(&bytes).expect("an identity");
    assert_eq!(identity.name, "htop");
    assert_eq!(identity.version, "3.3.0");
    assert_eq!(identity.release, "1.fc43");
    assert_eq!(identity.arch, "x86_64");
}

#[test]
fn a_bad_lead_magic_or_header_magic_is_refused() {
    let mut bytes = minimal_rpm("htop", "3.3.0", "1", "noarch");
    bytes[0] = 0;
    assert_eq!(identity_of(&bytes), Err(HeaderError::BadLeadMagic));
    let mut bytes = minimal_rpm("htop", "3.3.0", "1", "noarch");
    bytes[96] = 0;
    assert_eq!(identity_of(&bytes), Err(HeaderError::BadHeaderMagic));
    assert_eq!(identity_of(b"not a package"), Err(HeaderError::Truncated));
}

#[test]
fn a_truncated_file_is_refused_at_every_length() {
    let bytes = minimal_rpm("htop", "3.3.0", "1", "noarch");
    for length in [0, 10, 95, 96, 100, 111, 130, bytes.len() - 1] {
        assert_eq!(
            identity_of(&bytes[..length]),
            Err(HeaderError::Truncated),
            "{length}"
        );
    }
}

#[test]
fn an_index_count_over_the_cap_is_refused_before_anything_is_read_for_it() {
    let mut bytes = minimal_rpm("htop", "3.3.0", "1", "noarch");
    // the main header starts after the lead (96), the signature header (16 + 16 + 4) and 4 bytes of padding; its count is at +8
    let at = 96 + 36 + 4 + 8;
    bytes[at..at + 4].copy_from_slice(&(MAX_INDEX_ENTRIES + 1).to_be_bytes());
    assert_eq!(identity_of(&bytes), Err(HeaderError::TooManyEntries));
}

#[test]
fn a_store_length_over_the_cap_is_refused_and_one_longer_than_the_file_is_truncated() {
    let mut bytes = minimal_rpm("htop", "3.3.0", "1", "noarch");
    let at = 96 + 36 + 4 + 12;
    bytes[at..at + 4].copy_from_slice(&(MAX_STORE_BYTES + 1).to_be_bytes());
    assert_eq!(identity_of(&bytes), Err(HeaderError::TooLarge));
    bytes[at..at + 4].copy_from_slice(&MAX_STORE_BYTES.to_be_bytes());
    assert_eq!(identity_of(&bytes), Err(HeaderError::Truncated));
}

#[test]
fn an_offset_outside_the_store_or_a_string_without_its_end_is_refused() {
    let outside = header(&[(1000, 6, 99, 1)], b"htop\0");
    assert_eq!(
        identity_of(&file_of(&outside)),
        Err(HeaderError::OffsetOutsideStore)
    );
    let unended = header(&[(1000, 6, 0, 1)], b"htop");
    assert_eq!(
        identity_of(&file_of(&unended)),
        Err(HeaderError::OffsetOutsideStore)
    );
    let huge = header(&[(1000, 6, u32::MAX, 1)], b"htop\0");
    assert_eq!(
        identity_of(&file_of(&huge)),
        Err(HeaderError::OffsetOutsideStore)
    );
}

#[test]
fn a_name_that_is_not_a_string_tag_is_refused() {
    let binary = header(&[(1000, 7, 0, 4)], b"htop\0");
    assert_eq!(
        identity_of(&file_of(&binary)),
        Err(HeaderError::WrongType(1000))
    );
    let two = header(&[(1000, 6, 0, 2)], b"htop\0");
    assert_eq!(
        identity_of(&file_of(&two)),
        Err(HeaderError::WrongType(1000))
    );
}

#[test]
fn a_missing_or_doubled_tag_is_refused() {
    let without_name = header(&[(1001, 6, 0, 1)], b"3.3.0\0");
    assert_eq!(
        identity_of(&file_of(&without_name)),
        Err(HeaderError::Missing(1000))
    );
    let doubled = header(&[(1000, 6, 0, 1), (1000, 6, 0, 1)], b"htop\0");
    assert_eq!(
        identity_of(&file_of(&doubled)),
        Err(HeaderError::Malformed(1000))
    );
    let empty = header(&[(1000, 6, 0, 1)], b"\0");
    assert_eq!(
        identity_of(&file_of(&empty)),
        Err(HeaderError::Missing(1000))
    );
}
