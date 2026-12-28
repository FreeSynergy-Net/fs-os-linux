//! Rows of the own-window way: the proof is made only for a window of our own process, a covered, minimized or foreign window is refused,
//! and no pixels leave without a proof for the same take.
//!
//! Pattern: Fake source - the windows and their pixels are plain data; the contract's `grab` is the procedure under test.
#![cfg(any(target_os = "linux", target_os = "android"))]

use fs_os_contract::{
    Answer, ConsentKind, ConsentRequest, Refusal, RefusedReason, ScreenPart, ScreenTarget, TakeId,
    WindowId, ask_consent, grab,
};
use fs_os_linux_screen::{LinuxScreen, WindowInfo, WindowSource};

const OURS: u32 = 4242;
/// The id of the window that holds a window of another owner inside it.
const EMBEDDING: u64 = 77;
const TAKE: TakeId = TakeId([7; 16]);

#[derive(Clone)]
struct Fake(Vec<WindowInfo>);

impl WindowSource for Fake {
    fn windows(&self) -> Option<Vec<WindowInfo>> {
        Some(self.0.clone())
    }

    fn holds_other_owner(&self, id: u64, _owner: u32) -> bool {
        id == EMBEDDING
    }

    fn pixels(&self, id: u64) -> Result<(u32, u32, Vec<u8>), RefusedReason> {
        let one = self
            .0
            .iter()
            .find(|w| w.id == id)
            .ok_or(RefusedReason::Gone)?;
        let len = usize::try_from(one.width * one.height * 4).expect("size");
        Ok((one.width, one.height, vec![9; len]))
    }
}

struct NoDisplay;

impl WindowSource for NoDisplay {
    fn windows(&self) -> Option<Vec<WindowInfo>> {
        None
    }

    fn holds_other_owner(&self, _id: u64, _owner: u32) -> bool {
        true
    }

    fn pixels(&self, _id: u64) -> Result<(u32, u32, Vec<u8>), RefusedReason> {
        Err(RefusedReason::Unlookable)
    }
}

fn window(id: u64, pid: u32, x: i32, z: u32) -> WindowInfo {
    WindowInfo {
        id,
        pid: Some(pid),
        x,
        y: 0,
        width: 4,
        height: 2,
        z: (z, 0),
        minimized: false,
        readable: true,
    }
}

fn node(windows: Vec<WindowInfo>) -> LinuxScreen<Fake> {
    LinuxScreen::for_process(Fake(windows), OURS)
}

fn request(id: u64) -> ConsentRequest {
    ConsentRequest {
        target: ScreenTarget::Window(WindowId(id)),
        take: TAKE,
    }
}

fn code<T>(answer: &Answer<T>) -> &'static str {
    answer.as_ref().err().map_or("ok", |r| r.code())
}

#[test]
fn a_window_of_our_process_is_grabbed_with_its_proof() {
    let screen = node(vec![window(1, OURS, 0, 5)]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert_eq!(proof.kind(), ConsentKind::OwnWindow);
    let picture = grab(&screen, proof, &TAKE).expect("a picture");
    assert_eq!(picture.consent(), ConsentKind::OwnWindow);
    assert_eq!(
        (picture.pixels().width(), picture.pixels().height()),
        (4, 2)
    );
}

#[test]
fn a_window_of_another_process_gets_no_proof() {
    let screen = node(vec![window(2, OURS + 1, 0, 5)]);
    assert_eq!(code(&ask_consent(&screen, &request(2))), "not-trusted");
}

#[test]
fn an_unknown_window_is_gone() {
    let screen = node(vec![window(1, OURS, 0, 5)]);
    assert_eq!(code(&ask_consent(&screen, &request(9))), "gone");
}

#[test]
fn a_window_with_another_window_over_it_is_refused() {
    let screen = node(vec![window(1, OURS, 0, 1), window(2, OURS + 1, 2, 9)]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert_eq!(code(&grab(&screen, proof, &TAKE)), "covered");
}

#[test]
fn a_window_under_a_far_window_or_over_a_near_one_is_not_covered() {
    let screen = node(vec![
        window(1, OURS, 0, 5),
        window(2, OURS + 1, 100, 9),
        window(3, OURS + 1, 2, 1),
    ]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert!(grab(&screen, proof, &TAKE).is_ok());
}

#[test]
fn a_minimized_cover_does_not_cover() {
    let mut cover = window(2, OURS + 1, 2, 9);
    cover.minimized = true;
    let screen = node(vec![window(1, OURS, 0, 1), cover]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert!(grab(&screen, proof, &TAKE).is_ok());
}

#[test]
fn a_minimized_window_of_ours_is_refused() {
    let mut mine = window(1, OURS, 0, 5);
    mine.minimized = true;
    let screen = node(vec![mine]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert_eq!(code(&grab(&screen, proof, &TAKE)), "minimized");
}

#[test]
fn a_proof_of_one_take_is_refused_for_another() {
    let screen = node(vec![window(1, OURS, 0, 5)]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert_eq!(code(&grab(&screen, proof, &TakeId([8; 16]))), "wrong-take");
}

#[test]
fn a_whole_screen_is_not_offered() {
    let screen = node(vec![window(1, OURS, 0, 5)]);
    let ways = screen.ways().expect("ways");
    assert!(ways.window && !ways.screen);
    let asked = ConsentRequest {
        target: ScreenTarget::Screen(fs_os_contract::ScreenId(0)),
        take: TAKE,
    };
    assert_eq!(code(&ask_consent(&screen, &asked)), "no-screen");
}

#[test]
fn no_display_means_the_way_is_away() {
    let screen = LinuxScreen::for_process(NoDisplay, OURS);
    assert!(matches!(screen.ways(), Err(Refusal::Away(_))));
}

#[test]
fn a_window_whose_owner_the_server_cannot_say_gets_no_proof() {
    let mut claimed = window(1, OURS, 0, 5);
    claimed.pid = None;
    let screen = node(vec![claimed]);
    assert_eq!(code(&ask_consent(&screen, &request(1))), "not-trusted");
}

#[test]
fn an_unreadable_window_above_ours_counts_as_a_cover_wherever_it_is() {
    let mut unknown = window(2, OURS + 1, 500, 9);
    unknown.readable = false;
    let screen = node(vec![window(1, OURS, 0, 1), unknown]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert_eq!(code(&grab(&screen, proof, &TAKE)), "covered");
}

#[test]
fn an_unreadable_window_below_ours_is_no_cover() {
    let mut unknown = window(2, OURS + 1, 500, 0);
    unknown.readable = false;
    let screen = node(vec![window(1, OURS, 0, 1), unknown]);
    let proof = ask_consent(&screen, &request(1)).expect("a proof");
    assert!(grab(&screen, proof, &TAKE).is_ok());
}

#[test]
fn a_window_that_holds_another_owners_window_is_refused() {
    let screen = node(vec![window(EMBEDDING, OURS, 0, 5)]);
    let proof = ask_consent(&screen, &request(EMBEDDING)).expect("a proof");
    assert_eq!(code(&grab(&screen, proof, &TAKE)), "covered");
}
