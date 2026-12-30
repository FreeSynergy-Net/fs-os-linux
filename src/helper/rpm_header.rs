//! A small, bounded reader of the header of an rpm package file: the identity the file says it has (name, version, release, architecture).
//! The root helper reads it from its OWN copy (already measured against the digest of the signed plan) so the parser of the package database
//! tool never runs as root on the bytes before the package tool has checked the signature.
//!
//! Pattern: Parser (a fixed binary layout read once, front to back, with every length checked before it is used).
//!
//! The layout: the lead (96 bytes, magic `ED AB EE DB`), the signature header, padding to 8 bytes, the main header. A header is the magic
//! `8E AD E8 01`, 4 reserved bytes, the index count and the store size (both big-endian `u32`), the index (16 bytes per entry: tag, type,
//! offset, count) and the store. Only the tags NAME, VERSION, RELEASE and ARCH of the main header are read, and only as type STRING.
//!
//! Bounds (compiled, never data): the index of a header holds at most [`MAX_INDEX_ENTRIES`] entries, its store is at most [`MAX_STORE_BYTES`],
//! the whole read is capped by `take`, no buffer is sized by the file before the cap is checked (buffers grow with what is really read),
//! every offset and length is checked with checked arithmetic, and nothing panics: every refusal is a [`HeaderError`].
//!
//! The key id of the signature is NOT read (it sits inside an `OpenPGP` packet of the signature tag; see the card in the checklist).

use std::io::{ErrorKind, Read};
use std::path::Path;

/// The size of the lead in bytes.
const LEAD_BYTES: usize = 96;
/// The magic at the start of the lead.
const LEAD_MAGIC: [u8; 4] = [0xED, 0xAB, 0xEE, 0xDB];
/// The magic and version byte at the start of a header.
const HEADER_MAGIC: [u8; 4] = [0x8E, 0xAD, 0xE8, 0x01];
/// The size of the fixed part of a header (magic, reserved, index count, store size).
const HEADER_INTRO_BYTES: usize = 16;
/// The size of one index entry.
const ENTRY_BYTES: usize = 16;
/// The most index entries one header may hold.
pub const MAX_INDEX_ENTRIES: u32 = 4096;
/// The most bytes the store of one header may hold (16 MiB).
pub const MAX_STORE_BYTES: u32 = 16 * 1024 * 1024;
/// The longest string one tag may hold.
const MAX_STRING_BYTES: usize = 1024;
/// The type STRING of an index entry.
const TYPE_STRING: u32 = 6;

const TAG_NAME: u32 = 1000;
const TAG_VERSION: u32 = 1001;
const TAG_RELEASE: u32 = 1002;
const TAG_ARCH: u32 = 1022;

/// The most bytes the whole read may take: the lead, two headers at their bounds and the padding.
const READ_CAP: u64 = LEAD_BYTES as u64
    + 2 * (HEADER_INTRO_BYTES as u64
        + MAX_INDEX_ENTRIES as u64 * ENTRY_BYTES as u64
        + MAX_STORE_BYTES as u64)
    + 8;

/// What the header of a package file says the package is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpmIdentity {
    /// The package name (tag NAME).
    pub name: String,
    /// The upstream version (tag VERSION).
    pub version: String,
    /// The release (tag RELEASE).
    pub release: String,
    /// The architecture (tag ARCH).
    pub arch: String,
}

/// Why a package file does not read. Every case is a refusal; none is a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeaderError {
    /// The file could not be read (an error of the system, not of the bytes).
    Io,
    /// The file ends inside the lead or a header.
    Truncated,
    /// The lead does not start with the magic of a package file.
    BadLeadMagic,
    /// A header does not start with the magic of a header.
    BadHeaderMagic,
    /// A header holds more index entries than [`MAX_INDEX_ENTRIES`].
    TooManyEntries,
    /// A header says its store is longer than [`MAX_STORE_BYTES`].
    TooLarge,
    /// An entry names bytes outside the store, or a string without its end.
    OffsetOutsideStore,
    /// A wanted tag (the number) is not of the type STRING, or does not hold exactly one string.
    WrongType(u32),
    /// A wanted tag (the number) is missing or holds nothing.
    Missing(u32),
    /// A wanted tag (the number) appears twice, or its string is too long or not text.
    Malformed(u32),
}

/// One header: the entries (tag, type, offset, count) and the store they point into.
struct Header {
    entries: Vec<(u32, u32, u32, u32)>,
    store: Vec<u8>,
}

/// The identity inside the package file at `path`.
///
/// # Errors
/// A [`HeaderError`] for a file that cannot be opened or does not read as a package file.
pub fn identity_of_file(path: &Path) -> Result<RpmIdentity, HeaderError> {
    read_identity(std::fs::File::open(path).map_err(|_| HeaderError::Io)?)
}

/// The identity inside the package file `source`, reading at most [`READ_CAP`] bytes of it.
///
/// # Errors
/// A [`HeaderError`] for anything that does not read as a package file.
pub fn read_identity<R: Read>(source: R) -> Result<RpmIdentity, HeaderError> {
    let mut reader = source.take(READ_CAP);
    let mut lead = [0_u8; LEAD_BYTES];
    fill(&mut reader, &mut lead)?;
    if lead.first_chunk::<4>() != Some(&LEAD_MAGIC) {
        return Err(HeaderError::BadLeadMagic);
    }
    let signature = read_header(&mut reader)?;
    // the signature header is padded to a multiple of 8 bytes; the lead and the intro are, so only index and store count
    let body = signature
        .entries
        .len()
        .checked_mul(ENTRY_BYTES)
        .and_then(|index| index.checked_add(signature.store.len()))
        .ok_or(HeaderError::TooLarge)?;
    let mut padding = [0_u8; 8];
    let skip = (8 - body % 8) % 8;
    if let Some(part) = padding.get_mut(..skip) {
        fill(&mut reader, part)?;
    }
    let main = read_header(&mut reader)?;
    Ok(RpmIdentity {
        name: string_tag(&main, TAG_NAME)?,
        version: string_tag(&main, TAG_VERSION)?,
        release: string_tag(&main, TAG_RELEASE)?,
        arch: string_tag(&main, TAG_ARCH)?,
    })
}

/// Fills `buffer` completely or says why not.
fn fill<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), HeaderError> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            HeaderError::Truncated
        } else {
            HeaderError::Io
        }
    })
}

/// Reads exactly `count` bytes into a buffer that grows only with what is really there.
fn take_exact<R: Read>(reader: &mut R, count: usize) -> Result<Vec<u8>, HeaderError> {
    let mut bytes = Vec::new();
    reader
        .take(u64::try_from(count).map_err(|_| HeaderError::TooLarge)?)
        .read_to_end(&mut bytes)
        .map_err(|_| HeaderError::Io)?;
    if bytes.len() == count {
        Ok(bytes)
    } else {
        Err(HeaderError::Truncated)
    }
}

fn be32(bytes: &[u8]) -> Option<u32> {
    bytes
        .first_chunk::<4>()
        .map(|word| u32::from_be_bytes(*word))
}

/// Reads one header: the intro, the index and the store.
fn read_header<R: Read>(reader: &mut R) -> Result<Header, HeaderError> {
    let mut intro = [0_u8; HEADER_INTRO_BYTES];
    fill(reader, &mut intro)?;
    if intro.first_chunk::<4>() != Some(&HEADER_MAGIC) {
        return Err(HeaderError::BadHeaderMagic);
    }
    let count = intro
        .get(8..)
        .and_then(be32)
        .ok_or(HeaderError::Truncated)?;
    let store_bytes = intro
        .get(12..)
        .and_then(be32)
        .ok_or(HeaderError::Truncated)?;
    if count > MAX_INDEX_ENTRIES {
        return Err(HeaderError::TooManyEntries);
    }
    if store_bytes > MAX_STORE_BYTES {
        return Err(HeaderError::TooLarge);
    }
    let index_bytes = usize::try_from(count)
        .ok()
        .and_then(|entries| entries.checked_mul(ENTRY_BYTES))
        .ok_or(HeaderError::TooLarge)?;
    let index = take_exact(reader, index_bytes)?;
    let store = take_exact(
        reader,
        usize::try_from(store_bytes).map_err(|_| HeaderError::TooLarge)?,
    )?;
    let (chunks, _) = index.as_chunks::<ENTRY_BYTES>();
    let entries = chunks
        .iter()
        .filter_map(|entry| {
            let entry = entry.as_slice();
            Some((
                be32(entry)?,
                be32(entry.get(4..)?)?,
                be32(entry.get(8..)?)?,
                be32(entry.get(12..)?)?,
            ))
        })
        .collect();
    Ok(Header { entries, store })
}

/// The one string of the wanted `tag` of `header`.
fn string_tag(header: &Header, tag: u32) -> Result<String, HeaderError> {
    let mut found = header.entries.iter().filter(|entry| entry.0 == tag);
    let &(_, kind, offset, count) = found.next().ok_or(HeaderError::Missing(tag))?;
    if found.next().is_some() {
        return Err(HeaderError::Malformed(tag));
    }
    if kind != TYPE_STRING || count != 1 {
        return Err(HeaderError::WrongType(tag));
    }
    let rest = usize::try_from(offset)
        .ok()
        .and_then(|start| header.store.get(start..))
        .ok_or(HeaderError::OffsetOutsideStore)?;
    let end = rest
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(HeaderError::OffsetOutsideStore)?;
    let text = rest.get(..end).ok_or(HeaderError::OffsetOutsideStore)?;
    if text.is_empty() {
        return Err(HeaderError::Missing(tag));
    }
    if text.len() > MAX_STRING_BYTES {
        return Err(HeaderError::Malformed(tag));
    }
    String::from_utf8(text.to_vec()).map_err(|_| HeaderError::Malformed(tag))
}
