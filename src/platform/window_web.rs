//! The browser's window: the game draws on the page's canvas and the page hands it the input
//! (`wasm/web/main.js`). What the desktop's `window.rs` offers the rest of the platform layer,
//! under the same names. Everything runs on the one thread, so the state is in its variables; no
//! borrow of it is held across a pause.

use super::gl::Gl;
pub use super::input::{Input, fit, overlay_span};
use super::input::vk_of;
use crate::host::sync::Signal;
use crate::host::thread;
use crate::host::time::Instant;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;
use winit::keyboard::KeyCode;

#[link(wasm_import_module = "./page.js")]
unsafe extern "C" {
    /// call `frame_shown` when the browser has shown what was drawn
    fn request_frame();
    /// hide the mouse pointer over the canvas, or show it
    fn cursor(hidden: u32);
    /// the browser's own player for a movie (`movie`)
    fn movie_play(path: *const u8, length: usize, volume: f32);
    fn movie_state() -> u32;
    fn movie_pause(on: u32);
    fn movie_volume(volume: f32);
    fn movie_stop();
}

/// The H.264 copy of a movie (`wasm/tools/movies.mjs`), played by the browser over the game's
/// picture. Volumes are DirectShow's: hundredths of a dB, 0 full.
pub mod movie {
    pub const PLAYING: u32 = 0;
    pub const ENDED: u32 = 1;

    /// Play the data file at `path` (below the data folder).
    pub fn play(path: &str, volume_db: i32) {
        super::VIDEO_SHOWN.set(true);
        unsafe { super::movie_play(path.as_ptr(), path.len(), linear(volume_db)) }
    }

    /// `PLAYING`, `ENDED`, or anything else: it cannot be played.
    pub fn state() -> u32 {
        unsafe { super::movie_state() }
    }

    pub fn pause(on: bool) {
        unsafe { super::movie_pause(on as u32) }
    }

    pub fn volume(volume_db: i32) {
        unsafe { super::movie_volume(linear(volume_db)) }
    }

    pub fn stop() {
        super::VIDEO_SHOWN.set(false);
        unsafe { super::movie_stop() }
    }

    fn linear(volume_db: i32) -> f32 {
        10f32.powf(volume_db.min(0) as f32 / 2000.0)
    }
}

/// A video frame to show (0RGB pixels, w x h) or None.
type VideoFrame = Option<(Vec<u32>, u32, u32)>;

struct Window {
    canvas: web_sys::HtmlCanvasElement,
    /// made when the game opens its window
    gl: Option<Gl>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
    static INPUT: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
    static OVERLAY_SET: Cell<bool> = const { Cell::new(false) };
    static FRAMES: Cell<u32> = const { Cell::new(0) };
    static YIELDED: Cell<Option<Instant>> = const { Cell::new(None) };
    static CALLS: Cell<u32> = const { Cell::new(0) };
    static DISPLAY_HZ: Cell<f64> = const { Cell::new(0.0) };
    static VIDEO_SHOWN: Cell<bool> = const { Cell::new(false) };
}

/// A picture was drawn that the browser has not shown yet.
static AWAITING: Mutex<bool> = Mutex::new(false);
static SHOWN: Signal = Signal::new();

/// The page's canvas, before the game starts.
pub fn set_canvas(canvas: web_sys::HtmlCanvasElement) {
    WINDOW.with_borrow_mut(|w| *w = Some(Window { canvas, gl: None }));
}

fn with_window<R>(f: impl FnOnce(&mut Window) -> R) -> Option<R> {
    WINDOW.with_borrow_mut(|w| w.as_mut().map(f))
}

pub fn open(_title: &str) {
    with_window(|w| {
        if w.gl.is_none() {
            match Gl::from_canvas(&w.canvas) {
                Ok(gl) => w.gl = Some(gl),
                Err(e) => panic!("the canvas: {e}"),
            }
        }
    });
}

fn draw(w: &mut Window) {
    let (width, height) = (w.canvas.width(), w.canvas.height());
    let Some(gl) = &mut w.gl else { return };
    if width == 0 || height == 0 {
        return;
    }
    gl.draw(width, height, false, super::stats::on());
    *AWAITING.lock().unwrap_or_else(|e| e.into_inner()) = true;
}

/// Wait for the browser to show what was drawn (a hidden page shows nothing: not for long), give
/// the page its turn now and then, and wait up to `wait` as the desktop's event loop does.
pub fn pump(wait: Duration) {
    super::menumusic::poll();
    if *AWAITING.lock().unwrap_or_else(|e| e.into_inner()) {
        next_frame();
    }
    if !wait.is_zero() {
        thread::sleep(wait);
        YIELDED.set(Some(Instant::now()));
    } else if YIELDED.get().is_none_or(|t| t.elapsed() >= Duration::from_millis(8)) {
        thread::yield_now();
        YIELDED.set(Some(Instant::now()));
    }
}

/// Wait for the page's next frame, at which what was drawn is shown (a hidden page has none:
/// not for long).
pub fn next_frame() {
    let mut awaiting = AWAITING.lock().unwrap_or_else(|e| e.into_inner());
    *awaiting = true;
    unsafe { request_frame() };
    let until = Instant::now() + Duration::from_millis(100);
    while *awaiting {
        let (again, late) = SHOWN.wait(&AWAITING, awaiting, Some(until));
        awaiting = again;
        if late {
            break;
        }
    }
    *awaiting = false;
    YIELDED.set(Some(Instant::now()));
}

/// How many platform calls go by between looks at the clock: a look costs more than most calls.
const CALLS_A_LOOK: u32 = 32;

/// Give the page a turn when it has had none for a while: its sound asks for more only when the
/// game's threads pause, and loading a mission calls into the platform for seconds on end.
pub fn breathe() {
    let calls = CALLS.get().wrapping_add(1);
    CALLS.set(calls);
    if calls % CALLS_A_LOOK == 0 && page_waits() {
        thread::yield_now();
        yielded();
    }
}

/// The page has had no turn for a while.
pub fn page_waits() -> bool {
    YIELDED.get().is_none_or(|t| t.elapsed() >= Duration::from_millis(8))
}

/// The page has just had a turn.
pub fn yielded() {
    YIELDED.set(Some(Instant::now()));
}

/// The browser has shown the picture (`request_frame`).
pub fn frame_shown() {
    *AWAITING.lock().unwrap_or_else(|e| e.into_inner()) = false;
    SHOWN.notify_all();
}

pub fn next_input() -> Option<Input> {
    INPUT.with_borrow_mut(|q| q.pop_front())
}

pub fn present(pixels: &[u32], w: u32, h: u32) {
    with_window(|window| {
        if let Some(gl) = &mut window.gl {
            super::stats::picture();
            gl.frame(pixels, w, h);
            draw(window);
            FRAMES.set(FRAMES.get() + 1);
        }
    });
}

pub fn with_gl<R>(f: impl FnOnce(&mut Gl) -> R) -> Option<R> {
    with_window(|w| w.gl.as_mut().map(f)).flatten()
}

/// Show a texture something rendered (first row at the bottom), w x h, with a gamma.
pub fn show_texture(tex: glow::Texture, w: u32, h: u32, gamma: f32) {
    with_window(|window| {
        if let Some(gl) = &mut window.gl {
            super::stats::picture();
            gl.show(tex, w, h, gamma);
            draw(window);
            FRAMES.set(FRAMES.get() + 1);
        }
    });
}

/// The dialogs' layer over the picture.
pub fn set_overlay(overlay: Option<(Vec<u32>, u32, u32)>) {
    OVERLAY_SET.set(overlay.is_some());
    with_window(|window| {
        if let Some(gl) = &mut window.gl {
            gl.overlay(overlay.as_ref().map(|(px, w, h)| (&px[..], *w, *h)));
            draw(window);
            FRAMES.set(FRAMES.get() + 1);
        }
    });
}

/// A video's frame over the game's picture (`dshow`), or none.
pub fn set_video(frame: VideoFrame) {
    VIDEO_SHOWN.set(frame.is_some());
    with_window(|window| {
        if let Some(gl) = &mut window.gl {
            gl.video(frame.as_ref().map(|(px, w, h)| (&px[..], *w, *h)));
            draw(window);
            FRAMES.set(FRAMES.get() + 1);
        }
    });
}

/// For test builds: a video is on the screen.
#[cfg(feature = "web-test")]
pub fn video_shown() -> bool {
    VIDEO_SHOWN.get()
}

pub fn hide_cursor(hidden: bool) {
    unsafe { cursor(hidden as u32) };
}

/// The window's pixels to one of the dialogs' (`input::overlay_scale`).
pub fn overlay_scale() -> f32 {
    super::input::overlay_scale(frame_size(), window_size())
}

pub fn frame_size() -> (u32, u32) {
    with_window(|w| w.gl.as_ref().map(|g| (g.shown.1, g.shown.2))).flatten().unwrap_or((640, 480))
}

pub fn window_size() -> (u32, u32) {
    with_window(|w| (w.canvas.width(), w.canvas.height())).filter(|&(w, h)| w > 0 && h > 0).unwrap_or((1280, 960))
}

pub fn display_modes() -> ((u32, u32), Vec<(u32, u32)>) {
    (window_size(), Vec::new())
}

/// (none: our swap does not wait for the screen, so the frame rate keeps its own pace)
pub fn refresh_hz() -> Option<f64> {
    None
}

/// The screen's pictures a second, once the page has measured them (`set_display_hz`).
pub fn display_hz() -> Option<f64> {
    Some(DISPLAY_HZ.get()).filter(|&hz| hz > 0.0)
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

/// For test builds: whether the window's state is in use.
#[cfg(feature = "web-test")]
pub fn borrowed() -> bool {
    WINDOW.with(|w| w.try_borrow_mut().is_err())
}

// ---- what the page tells (between the game's threads' turns) -------------------------------------

fn push(i: Input) {
    INPUT.with_borrow_mut(|q| q.push_back(i));
}

/// The screen shows `hz` pictures a second.
pub fn set_display_hz(hz: f64) {
    DISPLAY_HZ.set(hz);
}

/// The canvas has `w` x `h` pixels now.
pub fn resize(w: u32, h: u32) {
    with_window(|window| {
        window.canvas.set_width(w);
        window.canvas.set_height(h);
        draw(window);
    });
}

/// The mouse at canvas pixel (x, y): told to the game in its picture's pixels.
pub fn input_move(x: i32, y: i32) {
    let ((fw, fh), (ww, wh)) = (frame_size(), window_size());
    let (ox, oy, s) = fit(fw, fh, ww, wh);
    let x = ((x as f64 - ox) / s).clamp(0.0, fw as f64 - 1.0);
    let y = ((y as f64 - oy) / s).clamp(0.0, fh as f64 - 1.0);
    push(Input::Move(x as i32, y as i32));
}

/// The captured mouse went `counts` to the right while the game hides the pointer (`mouse.rs`).
pub fn input_motion(counts: f32) {
    super::mouse::moved(counts);
}

/// 0 left, 1 right, 2 middle, 3 back, 4 forward.
pub fn input_button(n: u8, down: bool) {
    if n <= 4 {
        push(Input::Button(n, down));
    }
}

/// A key by its `KeyboardEvent.code`.
pub fn input_key(code: &str, down: bool, repeat: bool) {
    if let Some((vk, scan)) = key_code(code).and_then(vk_of) {
        push(Input::Key { vk, scan, down, repeat });
    }
}

pub fn input_char(c: u8) {
    push(Input::Char(c));
}

pub fn input_wheel(lines: i32) {
    if lines != 0 {
        push(Input::Wheel(lines));
    }
}

pub fn input_focus(on: bool) {
    push(Input::Focus(on));
}

/// The virtual key of a `KeyboardEvent.code`, 0 when the game has none.
pub fn vk(code: &str) -> u8 {
    key_code(code).and_then(vk_of).map_or(0, |(vk, _)| vk)
}

/// A DOM `KeyboardEvent.code` as winit's `KeyCode`: their names are the same.
fn key_code(code: &str) -> Option<KeyCode> {
    macro_rules! codes {
        ($($k:ident)*) => {
            match code {
                $(stringify!($k) => Some(KeyCode::$k),)*
                _ => None,
            }
        };
    }
    codes!(KeyA KeyB KeyC KeyD KeyE KeyF KeyG KeyH KeyI KeyJ KeyK KeyL KeyM KeyN KeyO KeyP KeyQ KeyR KeyS KeyT KeyU KeyV KeyW
        KeyX KeyY KeyZ Digit0 Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Numpad0 Numpad1 Numpad2 Numpad3
        Numpad4 Numpad5 Numpad6 Numpad7 Numpad8 Numpad9 F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Escape Enter NumpadEnter Space
        Tab Backspace ShiftLeft ShiftRight ControlLeft ControlRight AltLeft AltRight ArrowLeft ArrowUp ArrowRight ArrowDown
        Insert Delete Home End PageUp PageDown NumpadAdd NumpadSubtract NumpadMultiply NumpadDivide NumpadDecimal Minus Equal
        Comma Period Slash Semicolon Quote BracketLeft BracketRight Backslash Backquote Pause)
}

// ---- for the checks ------------------------------------------------------------------------------

/// Pictures shown so far.
pub fn frames() -> u32 {
    FRAMES.get()
}
