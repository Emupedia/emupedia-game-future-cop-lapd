//! The browser's window: the game draws on a canvas and the page hands it the input. What the
//! desktop's `window.rs` offers the rest of the platform layer, under the same names.
//!
//! (Task 5 of the menu plan fills the parts that draw and take input.)

use super::gl::Gl;
pub use super::input::{Input, fit, overlay_span};
use std::time::Duration;

/// A video frame to show (0RGB pixels, w x h) or None.
type VideoFrame = Option<(Vec<u32>, u32, u32)>;

pub fn open(_title: &str) {
    unimplemented!("the window is drawn by Task 5")
}

pub fn pump(_wait: Duration) {
    unimplemented!("the window is drawn by Task 5")
}

pub fn next_input() -> Option<Input> {
    None
}

pub fn present(_pixels: &[u32], _w: u32, _h: u32) {
    unimplemented!("the window is drawn by Task 5")
}

pub fn with_gl<R>(_f: impl FnOnce(&mut Gl) -> R) -> Option<R> {
    None
}

pub fn show_texture(_tex: glow::Texture, _w: u32, _h: u32, _gamma: f32) {
    unimplemented!("missions come with the plan after the menu's")
}

pub fn set_overlay(_overlay: Option<(Vec<u32>, u32, u32)>) {}

pub fn set_video(_frame: VideoFrame) {}

pub fn hide_cursor(_hidden: bool) {}

pub fn frame_size() -> (u32, u32) {
    (640, 480)
}

pub fn window_size() -> (u32, u32) {
    (1280, 960)
}

pub fn display_modes() -> ((u32, u32), Vec<(u32, u32)>) {
    ((1280, 960), Vec::new())
}

pub fn refresh_hz() -> Option<f64> {
    None
}

pub fn set_vsync(_on: bool) {}

pub fn is_fullscreen() -> bool {
    false
}

pub fn set_fullscreen(_on: bool) {}

pub fn set_window_size(_w: u32, _h: u32) {}

/// Scripted input (FCOP_INPUT) is for the desktop's tests.
pub fn script_text() -> &'static str {
    ""
}

pub fn key_name(_vk: u8, _scan: u8) -> Option<String> {
    None
}
