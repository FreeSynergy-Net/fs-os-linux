//! Rows of the portal reader that need no display: the PNG forms, a link or a pipe under the answered path, the file address.
//!
//! Pattern: none (rows).
use super::{answer_error, decode_png, file_path};
use crate::screen::ScreenRefusal;

fn png_of(color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 2, 1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(data)
        .unwrap();
    out
}

#[test]
fn grayscale_gray_alpha_and_sixteen_bit_pictures_are_read_as_rgba() {
    let gray = decode_png(png_of(
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[10, 200],
    ))
    .unwrap();
    assert_eq!(gray.rgba(), [10, 10, 10, 255, 200, 200, 200, 255]);
    let ga = decode_png(png_of(
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        &[10, 5, 200, 6],
    ))
    .unwrap();
    assert_eq!(ga.rgba(), [10, 10, 10, 5, 200, 200, 200, 6]);
    let deep = decode_png(png_of(
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0],
    ))
    .unwrap();
    assert_eq!((deep.width(), deep.height()), (2, 1));
    assert_eq!(deep.rgba().len(), 8);
}

#[test]
fn a_pipe_or_a_link_under_the_portal_path_is_refused_and_does_not_block() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.png");
    std::fs::write(
        &real,
        png_of(png::ColorType::Grayscale, png::BitDepth::Eight, &[1, 2]),
    )
    .unwrap();
    let link = dir.path().join("link.png");
    symlink(&real, &link).unwrap();
    assert!(super::read_png(&link).is_err());
    assert!(super::read_png(&real).is_ok());
    let pipe = dir.path().join("pipe.png");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &pipe,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_bits_truncate(0o600),
        0,
    )
    .unwrap();
    assert!(super::read_png(&pipe).is_err());
}

#[test]
fn a_file_uri_is_decoded_and_another_scheme_is_refused() {
    assert_eq!(
        file_path("file:///home/a/Pictures/Screenshot%20from%202026.png").unwrap(),
        std::path::PathBuf::from("/home/a/Pictures/Screenshot from 2026.png")
    );
    assert!(file_path("https://example.org/a.png").is_err());
    assert!(file_path("file:///a%2").is_ok());
}

#[test]
fn a_cancelled_dialog_is_cancelled_a_refused_one_is_refused_and_no_portal_is_unavailable() {
    use ashpd::desktop::ResponseError;
    assert_eq!(
        answer_error(ashpd::Error::Response(ResponseError::Cancelled)),
        ScreenRefusal::Cancelled
    );
    assert_eq!(
        answer_error(ashpd::Error::Response(ResponseError::Other)),
        ScreenRefusal::Refused
    );
    assert_eq!(
        answer_error(ashpd::Error::NoResponse),
        ScreenRefusal::Unavailable
    );
}
