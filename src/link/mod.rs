//! Module `link` of `fs-os-linux`: the Unix socket as a way: listen, accept and connect for a program of this user, behind the way of `fs_kernel_os::link`.
//!
//! Pattern: Strategy (one way among the ways of the system; [`UnixWay`] implements `fs_kernel_os::link::Way`) + Facade (declarations).
//! The code is the Unix part of the door of `fs-rpc`, moved here whole: the private socket folder, the lock file, the cleanup of a
//! stale socket and the rule that only this user's connections are served and only this user's server is reached. Who is on a
//! connection is read by the port crate (`SO_PEERCRED`), never here.

mod bound;
mod instances;
mod peer;
mod place;
mod stop;
mod stream;
mod unix_way;

pub use bound::BoundSocket;
pub use peer::PeerHold;
pub use unix_way::UnixWay;
