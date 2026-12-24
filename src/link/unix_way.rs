//! The Unix socket as a [`Way`]: the address and the two ends.
//!
//! Pattern: Strategy - one way among the ways of the system; see [`Way`].

use std::io;
use std::path::{Path, PathBuf};

use fs_kernel_os::link::{Instances, Link, Listener, StopSignal, Way, WayAddress};
use fs_kernel_types::{CheckedName as _, ProviderName};
use futures::future::LocalBoxFuture;

use crate::link::bound::bind_socket;
use crate::link::place::default_socket;
use crate::link::stream::connect;

/// Pattern: Strategy - the Unix socket way: an address is a path (`$XDG_RUNTIME_DIR/freesynergy/<program>.sock`), the caller of a
/// link is read with `SO_PEERCRED` by the port crate.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnixWay;

/// The address of a socket path: its text, or none when the path is no text.
fn address_of(path: &Path) -> Option<WayAddress> {
    path.to_str().map(WayAddress::of_way)
}

impl Way for UnixWay {
    fn address(&self, program: &ProviderName) -> Option<WayAddress> {
        // An address is text: a runtime folder that is not UTF-8 gives none (never a lossy path that is another place).
        default_socket(program.as_str()).and_then(|path| address_of(&path))
    }

    fn instances(&self) -> &dyn Instances {
        self
    }

    fn stop_signal(&self) -> &dyn StopSignal {
        &crate::link::stop::UnixStop
    }

    fn listen(&self, at: &WayAddress) -> LocalBoxFuture<'_, io::Result<Box<dyn Listener>>> {
        let path = PathBuf::from(at.text());
        Box::pin(async move { Ok(Box::new(bind_socket(&path).await?) as Box<dyn Listener>) })
    }

    fn connect(&self, at: &WayAddress) -> LocalBoxFuture<'_, io::Result<Box<dyn Link>>> {
        let path = PathBuf::from(at.text());
        Box::pin(async move { Ok(Box::new(connect(&path).await?) as Box<dyn Link>) })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use super::address_of;

    #[test]
    fn a_path_that_is_text_is_the_address_and_one_that_is_not_gives_none() {
        let at = address_of(Path::new("/run/u/freesynergy/x.sock")).expect("text");
        assert_eq!(at.text(), "/run/u/freesynergy/x.sock");
        assert!(address_of(Path::new(OsStr::from_bytes(b"/run/\xff/x.sock"))).is_none());
    }
}
