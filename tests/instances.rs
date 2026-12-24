//! The instances of the Unix way over a real socket: the server at an address is found, and this very process is never ended.
//!
//! Pattern: Test (a real socket in a private folder). Hand mutant: `find` answers no instance for a listening server.

#![cfg(any(target_os = "linux", target_os = "android"))]

use fs_kernel_os::link::{EndRefused, ExpectedProgram, Way, WayAddress};
use fs_os_linux::link::UnixWay;

fn run<F: std::future::Future>(f: F) -> F::Output {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&rt, f)
}

#[test]
fn the_server_at_an_address_is_found_and_is_this_process() {
    let dir = tempfile::tempdir().unwrap();
    let at = WayAddress::of_way(dir.path().join("i.sock").to_string_lossy());
    run(async {
        let way = UnixWay;
        let _listener = way.listen(&at).await.expect("listen");
        let found = way.instances().find(&at).await.expect("no error");
        let instance = found.expect("the listening server is found");
        assert_eq!(instance.number_for_report(), Some(std::process::id()));
        assert!(matches!(
            instance.end(&ExpectedProgram::SameUserOnly),
            Err(EndRefused::ThisProcess)
        ));
    });
}

#[test]
fn nothing_listens_and_find_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let at = WayAddress::of_way(dir.path().join("none.sock").to_string_lossy());
    run(async {
        assert!(UnixWay.instances().find(&at).await.is_err());
    });
}
