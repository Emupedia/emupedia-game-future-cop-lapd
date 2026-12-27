//! The browser build as wasm-bindgen reads it: the game's EXE and its translation's slot table
//! built in, and what the page calls. `wasm/build.mjs` sets the two paths.

#[cfg(feature = "web-test")]
mod checks;

use fcop::platform::shell::{self, Change};
use fcop::platform::window;
use wasm_bindgen::prelude::*;

static EXE: &[u8] = include_bytes!(env!("FCOP_EXE"));
static SLOTS: &[u8] = include_bytes!(concat!(env!("FCOP_GAME_DIR"), "/slots.bin"));

/// The game. The page runs it as the first thread (`sched.js`), so it is a plain export: it
/// pauses.
#[unsafe(no_mangle)]
pub extern "C" fn start() {
    fcop::web::start(EXE, SLOTS);
}

/// The server's file list, before the game starts (`host::web::fs`); refused with what is missing.
#[wasm_bindgen]
pub fn set_manifest(json: &str) -> Result<(), String> {
    fcop::host::web::fs::set_manifest(json)
}

/// A file the game wrote on an earlier visit, before it starts.
#[wasm_bindgen]
pub fn file_kept(path: &str, bytes: Vec<u8>) {
    fcop::host::web::fs::restore(path, bytes);
}

#[wasm_bindgen]
pub fn file_arrived(id: u32, bytes: Vec<u8>) {
    fcop::host::web::fs::answer(id, Some(bytes));
}

#[wasm_bindgen]
pub fn file_failed(id: u32) {
    fcop::host::web::fs::answer(id, None);
}

/// Pictures shown so far: the shell's frame rate counter.
#[wasm_bindgen]
pub fn frames() -> u32 {
    window::frames()
}

/// The running game's volumes, frame rate and keys as JSON (`platform::shell`); None before
/// the game has started.
#[wasm_bindgen]
pub fn shell_state() -> Option<String> {
    shell::state()
}

/// The software renderer (0) or the 3D one (1); taken in the menu or a paused mission.
#[wasm_bindgen]
pub fn shell_renderer(renderer: u8) {
    shell::push(Change::Renderer(renderer));
}

/// Effects (0), music (1) or movie (2) volume, 0...127.
#[wasm_bindgen]
pub fn shell_volume(which: u8, value: u8) {
    shell::push(Change::Volume { which, value });
}

/// The frame rate, None for the screen's.
#[wasm_bindgen]
pub fn shell_frame_rate(rate: Option<u32>) {
    shell::push(Change::FrameRate(rate));
}

/// How far the mouse turns the robot, percent; 0 off.
#[wasm_bindgen]
pub fn shell_mouse_turn(percent: u32) {
    shell::push(Change::MouseTurn(percent));
}

/// Whether a mission uses the mouse at all ("Steer with": Mouse or Keyboard).
#[wasm_bindgen]
pub fn shell_use_mouse(on: bool) {
    shell::push(Change::UseMouse(on));
}

/// What mouse button 0...4 (left, right, middle, back, forward) does beside the keys: a player's
/// (0, 1) times 15 plus the action, or less than 0 for nothing.
#[wasm_bindgen]
pub fn shell_mouse_bind(button: u8, action: i32) {
    shell::push(Change::MouseBind { button, action: u8::try_from(action).ok() });
}

/// The keyboard key of player 1 (0) or 2's action, 0 for none.
#[wasm_bindgen]
pub fn shell_bind(player: u8, action: u8, key: u8) {
    shell::push(Change::Bind { player, action, key });
}

/// The game's default keys.
#[wasm_bindgen]
pub fn shell_reset_keys() {
    shell::push(Change::ResetKeys);
}

/// The virtual key of a `KeyboardEvent.code`, 0 when the game has none.
#[wasm_bindgen]
pub fn shell_vk(code: &str) -> u8 {
    window::vk(code)
}

#[wasm_bindgen]
pub fn set_canvas(canvas: web_sys::HtmlCanvasElement) {
    window::set_canvas(canvas);
}

/// The screen's pictures a second, as the page measured them: the frame rate where the player
/// chose none.
#[wasm_bindgen]
pub fn set_display_hz(hz: f64) {
    window::set_display_hz(hz);
}

#[wasm_bindgen]
pub fn resize(width: u32, height: u32) {
    window::resize(width, height);
}

#[wasm_bindgen]
pub fn frame_shown() {
    window::frame_shown();
}

/// The player clicked or pressed a key: sound may start.
#[wasm_bindgen]
pub fn resume_audio() {
    fcop::platform::dsound::resume_output();
}

/// The next `frames` of the game's sound, left and right in turn (`page.js` plays them).
#[wasm_bindgen]
pub fn mix_audio(frames: u32) -> Vec<f32> {
    fcop::platform::dsound::mix_for_page(frames as usize)
}

#[wasm_bindgen]
pub fn input_move(x: i32, y: i32) {
    window::input_move(x, y);
}

#[wasm_bindgen]
pub fn input_motion(counts: f32) {
    window::input_motion(counts);
}

#[wasm_bindgen]
pub fn input_button(button: u8, down: bool) {
    window::input_button(button, down);
}

#[wasm_bindgen]
pub fn input_key(code: &str, down: bool, repeat: bool) {
    window::input_key(code, down, repeat);
}

#[wasm_bindgen]
pub fn input_char(c: u8) {
    window::input_char(c);
}

#[wasm_bindgen]
pub fn input_wheel(lines: i32) {
    window::input_wheel(lines);
}

#[wasm_bindgen]
pub fn input_focus(on: bool) {
    window::input_focus(on);
}
