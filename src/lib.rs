//! Dysterm: a terminal emulator drawn as a console still running in a building
//! nobody maintains.
//!
//! The flow of a frame: a [`session`] owns the pty and the character grid;
//! [`scene`] turns the visible grid and the furniture around it into quads;
//! [`render`] draws those quads into a flat texture and then puts that texture
//! behind curved glass. [`dial`] and [`glitch`] decide what is going wrong.

pub mod app;
pub mod boxdraw;
pub mod cli;
pub mod config;
pub mod dial;
pub mod editor;
pub mod font;
pub mod glitch;
pub mod input;
pub mod layout;
pub mod mouse;
pub mod palette;
pub mod panel;
pub mod plant;
pub mod render;
pub mod runes;
pub mod scene;
pub mod session;
pub mod snapshot;
