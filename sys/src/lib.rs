//! The part of Edgeless that talks to Windows. Nothing here knows about its own window.
#![cfg(windows)]
pub mod clone;
pub mod engine;
pub mod sound;
pub mod win;
pub mod window;
