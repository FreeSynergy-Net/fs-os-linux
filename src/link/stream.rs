//! The two ends of a Unix connection: accept (only this user's callers) and connect (only to this user's server).
//!
//! Pattern: Adapter - the accepted or connected `UnixStream` is a `Link` because the port reads its caller with `SO_PEERCRED`;
//! this file only decides who is let in.

use std::io;
use std::path::Path;

use fs_kernel_os::link::{Arrival, Link, Listener};
use futures::future::LocalBoxFuture;
use rustix::io::Errno;
use tokio::net::UnixStream;

use crate::link::bound::BoundSocket;

/// Whether the peer of `stream` is this user (its effective user id, as the kernel measured it at connect).
fn is_me(stream: &UnixStream) -> bool {
    let me = rustix::process::geteuid().as_raw();
    stream.peer_cred().is_ok_and(|c| c.uid() == me)
}

/// Connects to the socket at `path`; refuses a server that another user runs.
///
/// # Errors
/// Nothing listens there (the kind of the system's error), or the server is another user's (`PermissionDenied`).
pub(crate) async fn connect(path: &Path) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(path).await?;
    if !is_me(&stream) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is served by another user", path.display()),
        ));
    }
    Ok(stream)
}

impl Listener for BoundSocket {
    fn accept(&self) -> LocalBoxFuture<'_, io::Result<Arrival<Box<dyn Link>>>> {
        Box::pin(async move {
            Ok(match self.listener.accept().await {
                Ok((stream, _)) if is_me(&stream) => {
                    Arrival::Peer(Box::new(stream) as Box<dyn Link>)
                }
                Ok(_) => Arrival::Skip,
                Err(e) => match Errno::from_io_error(&e) {
                    Some(Errno::CONNABORTED) => Arrival::Skip,
                    Some(Errno::MFILE | Errno::NFILE | Errno::NOMEM | Errno::NOBUFS) => {
                        Arrival::Pause
                    }
                    _ => return Err(e),
                },
            })
        })
    }
}
