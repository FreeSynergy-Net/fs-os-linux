//! Rows against a real X server (`Xvfb`): the owner is measured by the server, an overlay of another window is a cover, a window of another
//! program gets no proof. The rows say SKIPPED on the screen when `Xvfb` is not installed; they never pass silently.
//!
//! Pattern: Real server - a throwaway virtual display of its own (no network socket), the test is the X client that makes the windows.
#![cfg(any(target_os = "linux", target_os = "android"))]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use fs_os_contract::{ConsentRequest, ScreenTarget, TakeId, WindowId, ask_consent, grab};
use fs_os_linux_screen::{LinuxScreen, X11Windows};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, WindowClass};
use x11rb::rust_connection::RustConnection;

const TAKE: TakeId = TakeId([3; 16]);

struct Server {
    child: Child,
    display: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start() -> Option<Server> {
    let display = format!(":{}", 200 + std::process::id() % 700);
    let child = Command::new("Xvfb")
        .args([&display, "-nolisten", "tcp", "-screen", "0", "320x240x24"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let server = Server { child, display };
    for _ in 0..50 {
        if RustConnection::connect(Some(&server.display)).is_ok() {
            return Some(server);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

fn window(conn: &RustConnection, x: i16, size: u16, colour: u32) -> u32 {
    let root = conn.setup().roots[0].root;
    let id = conn.generate_id().expect("an id");
    let aux = CreateWindowAux::new()
        .background_pixel(colour)
        .override_redirect(1);
    conn.create_window(
        0,
        id,
        root,
        x,
        10,
        size,
        size,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &aux,
    )
    .expect("create");
    conn.map_window(id).expect("map");
    conn.flush().expect("flush");
    id
}

fn request(id: u32) -> ConsentRequest {
    ConsentRequest {
        target: ScreenTarget::Window(WindowId(u64::from(id))),
        take: TAKE,
    }
}

#[test]
fn the_server_measures_the_owner_and_an_overlay_is_a_cover() {
    let Some(server) = start() else {
        eprintln!("SKIPPED: no Xvfb on this machine, the display rows did not run");
        return;
    };
    let (conn, _) = RustConnection::connect(Some(&server.display)).expect("connect");
    let ours = window(&conn, 10, 100, 0x00ff_0000);
    let screen = LinuxScreen::new(X11Windows::on_display(&server.display).expect("a display"));
    // our own window, nothing over it: a proof and the red pixels
    let proof = ask_consent(&screen, &request(ours)).expect("a proof");
    let picture = grab(&screen, proof, &TAKE).expect("a picture");
    assert_eq!(
        (picture.pixels().width(), picture.pixels().height()),
        (100, 100)
    );
    assert_eq!(&picture.pixels().rgba()[..4], &[255, 0, 0, 255]);
    // a window over it (override-redirect: no window manager lists it): a cover
    let _over = window(&conn, 60, 100, 0x0000_ff00);
    let proof = ask_consent(&screen, &request(ours)).expect("a proof");
    let refused = grab(&screen, proof, &TAKE).expect_err("covered");
    assert_eq!(refused.code(), "covered");
}

#[test]
fn a_window_of_another_program_gets_no_proof() {
    let Some(server) = start() else {
        eprintln!("SKIPPED: no Xvfb on this machine, the display rows did not run");
        return;
    };
    let Ok(mut other) = Command::new("xterm")
        .args(["-display", &server.display])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("SKIPPED: no xterm on this machine, the foreign window row did not run");
        return;
    };
    std::thread::sleep(Duration::from_millis(1500));
    let source = X11Windows::on_display(&server.display).expect("a display");
    let screen = LinuxScreen::new(source);
    let foreign = fs_os_linux_screen::WindowSource::windows(
        &X11Windows::on_display(&server.display).expect("a display"),
    )
    .expect("windows")
    .into_iter()
    .find(|w| w.pid == Some(other.id()) && w.readable);
    let _ = other.kill();
    let _ = other.wait();
    let foreign = foreign.expect("the window of the other program, owner measured by the server");
    let id = u32::try_from(foreign.id).expect("an id");
    let refused = ask_consent(&screen, &request(id));
    assert_eq!(refused.expect_err("no proof").code(), "not-trusted");
}
