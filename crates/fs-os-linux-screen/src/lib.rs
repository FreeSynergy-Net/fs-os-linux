//! `fs-os-linux-screen`: the screen way of Linux for the operating-system contract: ONE window of our own process, grabbed only against a
//! consent proof.
//!
//! Pattern: Template Method (the fixed procedure `grab` stays the contract's) over a Strategy (`WindowSource`: where the windows come from).
//! The node [`LinuxScreen`] implements `ScreenPart` and writes only `ways`, `now`, `ask_consent`, `window_facts` and `pixels_of`; it
//! never overrides `grab`. Under own-window consent the OS part itself measures that a window belongs to OUR process (its process id, never
//! a title) and whether another window lies over it; where the way reads a window's buffer from the screen (plain X11 without composite) a
//! covered window is refused, never grabbed. A window of another program, a whole screen and the portal way are not offered yet: they answer
//! a refusal or `Away`, and the take command is then absent for them.

#![cfg(any(target_os = "linux", target_os = "android"))]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod boot;
mod node;
mod source;
#[cfg(feature = "x11")]
mod x11;

pub use node::LinuxScreen;
pub use source::{WindowInfo, WindowSource};
#[cfg(feature = "x11")]
pub use x11::X11Windows;
