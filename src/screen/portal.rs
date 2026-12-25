//! The Wayland way: the system's own screenshot dialog over the XDG desktop portal (local D-Bus only, always interactive). The dialog is the person's act
//! and the operating system's consent. No `ashpd` type leaves this file.
//!
//! Pattern: Adapter – the `ashpd` crate behind one plain function. The file the portal writes belongs to the system: it is read once (opened without
//! following a link, plain file only, bounded) and never deleted or moved. Only the pixels leave.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::{ConsentKind, MAX_PICTURE_BYTES, ScreenPicture, ScreenRefusal};

/// Every failure to reach or read the portal's answer means the same to the caller: no picture here. The reason is not carried (it would only be text).
#[allow(clippy::needless_pass_by_value)]
fn unavailable<E>(_reason: E) -> ScreenRefusal {
    ScreenRefusal::Unavailable
}

/// Asks the system's dialog and returns the picture the person chose.
pub(super) fn ask() -> Result<ScreenPicture, ScreenRefusal> {
    let uri = request_uri()?;
    read_png(&file_path(&uri)?)
}

fn request_uri() -> Result<String, ScreenRefusal> {
    use ashpd::desktop::screenshot::Screenshot;
    futures_lite::future::block_on(async {
        Screenshot::request()
            .interactive(true)
            .modal(true)
            .send()
            .await?
            .response()
            .map(|answer| answer.uri().as_str().to_owned())
    })
    .map_err(answer_error)
}

/// What the portal's failure means for the person: closed dialog, refusal, or no portal.
pub(super) fn answer_error(error: ashpd::Error) -> ScreenRefusal {
    use ashpd::desktop::ResponseError;
    match error {
        ashpd::Error::Response(ResponseError::Cancelled) => ScreenRefusal::Cancelled,
        ashpd::Error::Response(_) => ScreenRefusal::Refused,
        other => unavailable(other),
    }
}

/// `file:///a%20b.png` to the path `/a b.png`; any other scheme is refused (the portal answers a local file).
fn file_path(uri: &str) -> Result<PathBuf, ScreenRefusal> {
    let rest = uri
        .strip_prefix("file://")
        .ok_or_else(|| unavailable("the portal answered something that is not a local file"))?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(unavailable)?;
            out.push(u8::from_str_radix(hex, 16).map_err(unavailable)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out)
        .map(PathBuf::from)
        .map_err(unavailable)
}

/// Opens `path` to read without following a link at its last part; a pipe under that name does not block the open.
fn open_no_follow(path: &Path) -> std::io::Result<std::fs::File> {
    use rustix::fs::OFlags;
    use std::os::unix::fs::OpenOptionsExt;
    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits();
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(i32::try_from(flags).map_err(std::io::Error::other)?)
        .open(path)
}

/// A PNG from the portal as a picture: plain file, at most [`MAX_PICTURE_BYTES`] long, decoded size bounded by the same number.
fn read_png(path: &Path) -> Result<ScreenPicture, ScreenRefusal> {
    let file = open_no_follow(path).map_err(unavailable)?;
    if !file.metadata().map_err(unavailable)?.is_file() {
        return Err(unavailable(
            "the portal answered something that is not a plain file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unavailable)?;
    if bytes.len() as u64 > MAX_PICTURE_BYTES {
        return Err(unavailable("the portal picture is larger than the limit"));
    }
    decode_png(bytes)
}

/// The pixels of a PNG as RGBA: palette, grayscale, 16 bit and transparency are all brought to 8 bit.
fn decode_png(bytes: Vec<u8>) -> Result<ScreenPicture, ScreenRefusal> {
    let limit = usize::try_from(MAX_PICTURE_BYTES).map_err(unavailable)?;
    let mut decoder =
        png::Decoder::new_with_limits(std::io::Cursor::new(bytes), png::Limits { bytes: limit });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(unavailable)?;
    let mut buffer = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| unavailable("size overflow"))?
    ];
    let info = reader.next_frame(&mut buffer).map_err(unavailable)?;
    buffer.truncate(info.buffer_size());
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => buffer.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buffer
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => {
            return Err(unavailable(
                "the portal picture stayed indexed after expansion",
            ));
        }
    };
    ScreenPicture::new(info.width, info.height, rgba, ConsentKind::OsDialog)
}

#[cfg(test)]
mod tests;
