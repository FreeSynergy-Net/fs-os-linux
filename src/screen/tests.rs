//! Rows of the facade that need no display: the way fits the session, a refused answer is an error and leaves no file, the picture's guards.
//!
//! Pattern: none (rows).

use super::{
    ConsentKind, MAX_PICTURE_BYTES, ScreenPicture, ScreenRefusal, ScreenTarget, SessionKind,
    take_in,
};

#[test]
fn a_whole_screen_on_wayland_is_unavailable_and_returns_no_picture() {
    assert_eq!(
        take_in(SessionKind::Wayland, ScreenTarget::WholeScreen).unwrap_err(),
        ScreenRefusal::Unavailable
    );
}

#[test]
fn a_take_that_fails_leaves_no_file_behind() {
    let dir = tempfile::tempdir().unwrap();
    let before = std::env::current_dir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let answer = take_in(SessionKind::Wayland, ScreenTarget::WholeScreen);
    std::env::set_current_dir(before).unwrap();
    assert!(answer.is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn the_session_is_read_from_the_variables() {
    let wayland = |name: &str| (name == "WAYLAND_DISPLAY").then(|| "wayland-0".to_owned());
    let typed = |name: &str| (name == "XDG_SESSION_TYPE").then(|| "wayland".to_owned());
    let x11 = |name: &str| (name == "XDG_SESSION_TYPE").then(|| "x11".to_owned());
    let empty = |name: &str| (name == "WAYLAND_DISPLAY").then(String::new);
    assert_eq!(SessionKind::from_vars(wayland), SessionKind::Wayland);
    assert_eq!(SessionKind::from_vars(typed), SessionKind::Wayland);
    assert_eq!(SessionKind::from_vars(x11), SessionKind::Other);
    assert_eq!(SessionKind::from_vars(empty), SessionKind::Other);
}

#[test]
fn a_picture_must_match_its_size_and_is_never_empty() {
    assert!(ScreenPicture::new(2, 1, vec![0; 8], ConsentKind::None).is_ok());
    for (w, h, len) in [(0, 1, 0), (1, 0, 0), (2, 1, 7), (2, 1, 9)] {
        assert!(
            ScreenPicture::new(w, h, vec![0; len], ConsentKind::OsDialog).is_err(),
            "{w}x{h} {len}"
        );
    }
    let too_big = u32::try_from(MAX_PICTURE_BYTES / 4).unwrap() + 1;
    assert!(ScreenPicture::new(too_big, 1, Vec::new(), ConsentKind::None).is_err());
}

#[test]
fn the_picture_carries_its_consent_kind_and_hides_its_pixels_in_debug() {
    let picture = ScreenPicture::new(1, 1, vec![9, 9, 9, 9], ConsentKind::OsDialog).unwrap();
    assert_eq!(picture.consent(), ConsentKind::OsDialog);
    assert_eq!((picture.width(), picture.height()), (1, 1));
    assert!(!format!("{picture:?}").contains('9'));
    assert_eq!(picture.into_rgba(), vec![9, 9, 9, 9]);
}
