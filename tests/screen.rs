//! Rows that need a real session: they SKIP (print why, pass) when there is no display or no portal, so a headless runner stays green.
#![cfg(any(target_os = "linux", target_os = "android"))]

use fs_os_linux::screen::{ScreenTarget, SessionKind, take};

fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|v| !v.is_empty()))
}

#[test]
fn a_whole_screen_on_wayland_is_refused_and_on_x11_is_a_picture_or_an_error() {
    if !has_display() {
        eprintln!("skipped: no display in this session");
        return;
    }
    let answer = take(ScreenTarget::WholeScreen);
    match SessionKind::detect() {
        SessionKind::Wayland => assert!(answer.is_err()),
        SessionKind::Other => match answer {
            Ok(picture) => assert_eq!(
                picture.rgba().len(),
                picture.width() as usize * picture.height() as usize * 4
            ),
            Err(why) => eprintln!("skipped: the display does not answer ({why})"),
        },
    }
}

#[test]
fn the_window_dialog_is_never_taken_without_a_person() {
    // The system's dialog needs a person at a Wayland session: this row only proves the headless answer is an error, never a picture.
    if has_display() {
        eprintln!("skipped: a display exists; the dialog would need a person");
        return;
    }
    assert!(take(ScreenTarget::Window).is_err());
}
