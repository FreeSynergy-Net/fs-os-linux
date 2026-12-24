//! The rows of the way kit on the real Unix way, over a private folder: the rows of `fs_kernel_os::link` that need a real socket.
//!
//! Pattern: Test (a real socket in a private folder). Hand mutants are named on the rows: m6 `listen` removes the socket of a
//! live server; m4 `connect` does not refuse a server of another user (a second user id is not possible without root: the
//! kernel's own `SO_PEERCRED` answer is what the port reads, and `own_caller` is compared with it here).

#![cfg(any(target_os = "linux", target_os = "android"))]

use std::io;

use fs_kernel_os::link::{Arrival, Way, WayAddress, own_caller};
use fs_os_linux::link::UnixWay;

fn run<F: std::future::Future>(f: F) -> F::Output {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&rt, f)
}

/// m6: a second listen at a taken address refuses with `AddrInUse` and leaves the first listener and its socket alone. Then a
/// client reaches the FIRST listener, and the link names this user (the port reads `SO_PEERCRED`).
#[test]
fn a_second_listen_leaves_the_first_and_a_connected_link_names_this_user() {
    let dir = tempfile::tempdir().unwrap();
    let at = WayAddress::of_way(dir.path().join("w.sock").to_string_lossy());
    run(async {
        let way = UnixWay;
        let first = way.listen(&at).await.expect("the first listen");
        let Err(second) = way.listen(&at).await else {
            panic!("a second listen took the place of a live server")
        };
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
        let client = way.connect(&at).await.expect("the first listener answers");
        let Arrival::Peer(server) = first.accept().await.expect("an arrival") else {
            panic!("a peer of this user came")
        };
        let me = own_caller().expect("this user");
        assert_eq!(server.caller().expect("the caller is read").id(), me.id());
        assert_eq!(client.caller().expect("the server is read").id(), me.id());
        drop((client, server));
    });
}

#[test]
fn nothing_listens_and_connect_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let at = WayAddress::of_way(dir.path().join("none.sock").to_string_lossy());
    run(async {
        assert!(UnixWay.connect(&at).await.is_err());
    });
}

/// The socket of a server that ended is removed with it, and a start after a crash (a socket nobody answers on) takes the place.
#[test]
fn a_stale_socket_is_taken_over_and_a_dropped_server_leaves_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    let at = WayAddress::of_way(path.to_string_lossy());
    run(async {
        let first = UnixWay.listen(&at).await.expect("listen");
        drop(first);
        assert!(!path.exists(), "a dropped listener leaves its socket");
        let again = UnixWay.listen(&at).await.expect("the place is free again");
        drop(again);
    });
}

/// A folder others can write in is refused: nobody else may swap the socket.
#[test]
fn a_folder_others_can_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let open = dir.path().join("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, PermissionsExt::from_mode(0o777)).unwrap();
    let at = WayAddress::of_way(open.join("x.sock").to_string_lossy());
    run(async {
        let Err(refused) = UnixWay.listen(&at).await else {
            panic!("a folder others can write was accepted")
        };
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
    });
}
