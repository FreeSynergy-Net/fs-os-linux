//! The running server at a socket, found by its peer credentials and ended through a handle.
//!
//! Pattern: Strategy ([`Instances`] of the Unix way) + Proxy (a pidfd stands for the process; nothing acts on a bare number).
//! On Linux the pid the kernel named for the connection (`SO_PEERCRED`) is turned into a pidfd AT ONCE; every proof (same user,
//! the program file, not this process, still alive) is read while the pidfd is held, so the files read belong to that process
//! (a pid cannot be reused while its process exists), and the signal goes through the pidfd. Other Unix systems have no such handle:
//! their instance answers `Unknown` and nothing is ended (the person is asked).

use std::io;

use fs_kernel_os::link::{Instance, Instances, WayAddress};
use futures::future::LocalBoxFuture;

use crate::link::stream::connect;
use crate::link::unix_way::UnixWay;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(test, not(target_os = "linux")))]
mod unknown;

impl Instances for UnixWay {
    fn find(&self, at: &WayAddress) -> LocalBoxFuture<'_, io::Result<Option<Box<dyn Instance>>>> {
        let path = std::path::PathBuf::from(at.text());
        Box::pin(async move {
            let link = connect(&path).await?;
            let caller =
                fs_kernel_os::link::CallerSource::caller(&link).map_err(io::Error::other)?;
            let Some(pid) = caller.pid() else {
                return Ok(None);
            };
            #[cfg(target_os = "linux")]
            {
                Ok(Some(
                    Box::new(linux::PidfdInstance::open(pid)?) as Box<dyn Instance>
                ))
            }
            #[cfg(not(target_os = "linux"))]
            {
                Ok(Some(
                    Box::new(unknown::UnknownInstance::of(pid)) as Box<dyn Instance>
                ))
            }
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
