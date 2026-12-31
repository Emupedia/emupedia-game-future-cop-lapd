//! What the checks in `wasm/test` call.

use crate::{EXE, SLOTS};
use fcop::image::Image;
use fcop::platform;
use fcop::ver::Us;
use wasm_bindgen::prelude::*;

/// The game's own strchr finds 'l' in "hello": 2.
#[wasm_bindgen]
pub fn smoke() -> u32 {
    fcop::web::hook_panics();
    fcop::web::install(SLOTS);
    let img = Image::from_bytes(EXE.to_vec()).expect("the EXE");
    let mut c = platform::load_game(&img, "/data/FCopLAPD".into());
    let text = platform::new_cstr("hello");
    platform::guest_call(&mut c, Us(0x4780d0).at(), &[text, 'l' as u32]) - text
}

/// The passes over the finished picture that did something since the last call
/// (`platform::glide::take_passes`).
#[wasm_bindgen]
pub fn passes() -> u32 {
    platform::glide::take_passes()
}

/// Switch an effect while the game runs: 0 ambient occlusion, 1 dynamic lights, 2 heat shimmer,
/// 3 bloom, 4 shadows (0 off, 1 screen-space, 2 shadow map), 5 lit smoke, 6 the highlight of
/// what a press can work on.
#[wasm_bindgen]
pub fn set_effect(which: u32, value: u32) {
    use platform::shadows::Mode;
    match which {
        0 => platform::ao::set_enabled(value != 0),
        1 => platform::lights::set_enabled(value != 0),
        2 => platform::heat::set_enabled(value != 0),
        3 => platform::bloom::set_enabled(value != 0),
        4 => platform::shadows::set_mode(match value {
            1 => Mode::ScreenSpace,
            2 => Mode::Map,
            _ => Mode::Off,
        }),
        5 => platform::lights::set_smoke(value != 0),
        _ => platform::highlight::set_enabled(value != 0),
    }
}

/// The robot, what a press can work on, and what is lit (`platform::highlight::report`).
#[wasm_bindgen]
pub fn highlights() -> String {
    platform::highlight::report()
}

/// Take press spots to have nothing standing at them (`platform::highlight::BARE`).
#[wasm_bindgen]
pub fn bare_spots(on: bool) {
    platform::highlight::BARE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Player 1's robot made whole again.
#[wasm_bindgen]
pub fn heal() {
    platform::highlight::heal()
}

/// Player 1's robot put somewhere, turned to `yaw` (4096 a turn).
#[wasm_bindgen]
pub fn place(x: i32, y: i32, z: i32, yaw: u16) {
    platform::highlight::place(x, y, z, yaw)
}

/// Every Crime War mission open and `chosen` (0...7) the one to start: the menu shows it once its
/// panel is built again ("map" there and back).
#[wasm_bindgen]
pub fn open_mission(chosen: u8) {
    let m = platform::mem();
    let progress = Us(0x511e00).at();
    m.wr8(progress + 1, chosen);
    m.wr8(progress + 2, 7);
}

/// The game's display list: its start, its end (where the next record goes) and its size in
/// bytes.
fn list() -> (u32, u32, u32) {
    let m = platform::mem();
    let start = m.rd32(Us(0x499b0c).at());
    (start, m.rd32(Us(0x511dc0).at()), platform::block_size(start))
}

/// Mark the display list's unused records, to see how far the pictures from now on write.
#[wasm_bindgen]
pub fn mark_draw_list() {
    let (start, end, size) = list();
    platform::mem().slice(end, (start + size - end) as usize).fill(0xcd);
}

/// The most records written since `mark_draw_list`, and how many the list has room for.
#[wasm_bindgen]
pub fn draw_list() -> Vec<u32> {
    let (start, _, size) = list();
    let used = platform::mem().slice(start, size as usize).iter().rposition(|&b| b != 0xcd).map_or(0, |k| k as u32 / 0x38 + 1);
    vec![used, size / 0x38]
}

/// The mission under way ended as the game's script ends it: won or lost.
#[wasm_bindgen]
pub fn end_mission(won: bool) {
    let m = platform::mem();
    let game = m.rd32(Us(0x511f80).at());
    m.wr32(game + 0x40, m.rd32(game + 0x44).wrapping_sub(u32::from(!won)));
    m.wr32(Us(0x511fb8).at(), 0xb);
}

/// The 3D renderer once closed with its picture still the window's (`platform::glide::LEFT_SHOWN`).
#[wasm_bindgen]
pub fn picture_left_shown() -> bool {
    platform::glide::LEFT_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
}

#[wasm_bindgen]
pub fn depth_buffer() -> bool {
    platform::glide::has_depth_buffer()
}

#[wasm_bindgen]
pub fn audio_callbacks() -> u32 {
    platform::dsound::output_callbacks()
}

#[wasm_bindgen]
pub fn audio_peak() -> f32 {
    platform::dsound::output_peak()
}

#[wasm_bindgen]
pub fn video_shown() -> bool {
    platform::window::video_shown()
}

#[wasm_bindgen]
pub fn animation_blends() -> u32 {
    platform::anim::blends()
}

/// Whether the open dialog made from `template` has the control `id`.
#[wasm_bindgen]
pub fn dialog_has(template: u32, id: u32) -> bool {
    platform::dialog::text_in(template, id).is_some()
}

/// What it says, none when there is none such.
#[wasm_bindgen]
pub fn dialog_text(template: u32, id: u32) -> Option<String> {
    platform::dialog::text_in(template, id)
}

/// Where control `id` of the open dialog made from `template` is: [x0, y0, x1, y1] in the
/// menu's 640x480, empty when it has none shown.
#[wasm_bindgen]
pub fn dialog_place(template: u32, id: u32) -> Vec<i32> {
    platform::dialog::face_in(template, id).map_or(Vec::new(), |r| r.to_vec())
}

/// The size missions are drawn at.
#[wasm_bindgen]
pub fn render_size() -> Vec<u32> {
    let (w, h) = platform::display::render_size();
    vec![w, h]
}

/// The first player's place in the mission (20.12 fixed point), empty outside one.
#[wasm_bindgen]
pub fn player_position() -> Vec<i32> {
    let m = platform::mem();
    let actor = m.rd32(Us(0x511fd0).at());
    if actor == 0 {
        return Vec::new();
    }
    (0..3).map(|k| m.rd32(actor + 0x50 + 4 * k) as i32).collect()
}

/// Which way the first player's robot faces (4096 a turn), -1 outside a mission.
#[wasm_bindgen]
pub fn player_heading() -> i32 {
    let m = platform::mem();
    match m.rd32(Us(0x511fd0).at()) {
        0 => -1,
        actor => i32::from(m.rd16(actor + 0xb0) & 0xfff),
    }
}

/// Where the game is: 4 playing a mission, 8 paused; -1 in the main menu.
#[wasm_bindgen]
pub fn game_state() -> i32 {
    let m = platform::mem();
    match m.rd32(Us(0x511fb8).at()) {
        0 if m.rd8(Us(0x499a9c).at()) != 0 => -1,
        state => state as i32,
    }
}

/// The software renderer's triangle: 0 the game's code, 1 ours, 2 both compared.
#[wasm_bindgen]
pub fn sw_mode(mode: u32) {
    platform::sw_raster::set_mode(mode);
}

/// Compare mode's counts: triangles compared, triangles that differed, other kinds left to the
/// game.
#[wasm_bindgen]
pub fn sw_counts() -> Vec<u32> {
    platform::sw_raster::counts().to_vec()
}

/// How often the game's wait for its next frame has looked at the clock.
#[wasm_bindgen]
pub fn frame_waits() -> u32 {
    platform::fps::waits()
}

/// The projected points kept for the 3D renderer's passes.
#[wasm_bindgen]
pub fn depth_points() -> u32 {
    platform::ao::kept() as u32
}

/// The software walker's frame check: frames compared, frames that differed.
#[wasm_bindgen]
pub fn sw_walks() -> Vec<u32> {
    platform::sw_walk::counts().to_vec()
}

#[wasm_bindgen]
pub fn dialog_crowded() -> String {
    platform::dialog::crowded().join("; ")
}

#[wasm_bindgen]
pub fn dialog_scale() -> f32 {
    platform::dialog::drawn_scale()
}

#[wasm_bindgen]
pub fn dialog_open() -> bool {
    platform::dialog::any_open()
}

#[wasm_bindgen]
pub fn selftest_clock() -> f64 {
    fcop::web::hook_panics();
    fcop::web::clock_probe()
}

static RESULT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// (run by the page as the first thread, so a plain export: it pauses)
#[unsafe(no_mangle)]
pub extern "C" fn selftest_threads() {
    fcop::web::hook_panics();
    let result = fcop::web::selftest::threads();
    *RESULT.lock().unwrap() = result;
}

#[wasm_bindgen]
pub fn selftest_result() -> String {
    RESULT.lock().unwrap().clone()
}

static FILES: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

#[unsafe(no_mangle)]
pub extern "C" fn selftest_files() {
    fcop::web::hook_panics();
    let result = fcop::web::selftest::files();
    *FILES.lock().unwrap() = result;
}

#[wasm_bindgen]
pub fn selftest_files_result() -> String {
    FILES.lock().unwrap().clone()
}

#[unsafe(no_mangle)]
pub extern "C" fn selftest_kept() {
    fcop::web::hook_panics();
    let result = fcop::web::selftest::kept();
    *FILES.lock().unwrap() = result;
}

#[unsafe(no_mangle)]
pub extern "C" fn selftest_hidden() {
    fcop::web::selftest::hidden();
}

#[wasm_bindgen]
pub fn selftest_guest_ms() -> f64 {
    fcop::web::selftest::guest_ms()
}
