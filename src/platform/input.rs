//! What the window speaks to the game in, the same for the desktop's window (`window.rs`) and
//! the browser's canvas (`window_web.rs`): input events, key codes, and where a frame lands.

use winit::keyboard::KeyCode;

/// Input for the game, in game terms: Windows virtual-key codes and frame pixels.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Key { vk: u8, scan: u8, down: bool, repeat: bool },
    Char(u8),
    Move(i32, i32),
    /// 0 left, 1 right, 2 middle, 3 back/X1, 4 forward/X2
    Button(u8, bool),
    /// mouse wheel: lines, positive away from the user
    Wheel(i32),
    Close,
    Focus(bool),
    /// scripted only: a dword written to guest memory (address, value)
    Poke(u32, u32),
    /// scripted only: a debug cheat (`cheats::CHEATS`)
    Cheat(usize),
    /// scripted only: a control of the scripted pad (`dinput::CONTROLS`) and its value
    Pad(usize, f32),
    /// scripted only: the mouse a mission holds went this many counts to the right (`mouse.rs`)
    Motion(i32),
}

/// The 4:3 part in the middle of a frame of w x h, where dialogs are shown: x offset and width.
pub fn overlay_span(w: u32, h: u32) -> (u32, u32) {
    let ow = w.min(h * 4 / 3);
    ((w - ow) / 2, ow)
}

/// Where a frame of w x h lands in a window of ww x wh: offset and scale.
pub fn fit(w: u32, h: u32, ww: u32, wh: u32) -> (f64, f64, f64) {
    let s = (ww as f64 / w as f64).min(wh as f64 / h as f64);
    ((ww as f64 - w as f64 * s) / 2.0, (wh as f64 - h as f64 * s) / 2.0, s)
}

/// How many of the window's pixels one of the dialogs' (the menu's 640x480) is where they are
/// shown: over a frame of `frame`'s size, in a window of `window`'s.
pub fn overlay_scale(frame: (u32, u32), window: (u32, u32)) -> f32 {
    let (_, _, s) = fit(frame.0.max(1), frame.1.max(1), window.0, window.1);
    ((frame.1 as f64 * s / 480.0) as f32).clamp(0.5, 4.0)
}

#[cfg(test)]
mod overlay_tests {
    #[test]
    fn the_dialogs_are_drawn_at_the_windows_pixels() {
        let scale = super::overlay_scale;
        assert_eq!(scale((640, 480), (1344, 1008)), 2.1);
        // a wide picture, its dialogs 4:3 in the middle
        assert_eq!(scale((1706, 960), (1920, 1080)), 2.25);
        // neither too fine to draw in time nor too coarse to read
        assert_eq!(scale((640, 480), (6400, 4800)), 4.0);
        assert_eq!(scale((640, 480), (160, 120)), 0.5);
    }
}

/// A key as Windows has it: virtual-key code and scan code.
pub(crate) fn vk_of(k: KeyCode) -> Option<(u8, u8)> {
    use KeyCode::*;
    let letters = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU,
        KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const LETTER_SCAN: [u8; 26] =
        [0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c];
    if let Some(i) = letters.iter().position(|&l| l == k) {
        return Some((b'A' + i as u8, LETTER_SCAN[i]));
    }
    let digits = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    if let Some(i) = digits.iter().position(|&d| d == k) {
        return Some((b'0' + i as u8, if i == 0 { 0x0b } else { 1 + i as u8 }));
    }
    let pad = [Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9];
    const PAD_SCAN: [u8; 10] = [0x52, 0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49];
    if let Some(i) = pad.iter().position(|&d| d == k) {
        return Some((0x60 + i as u8, PAD_SCAN[i]));
    }
    let f = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    if let Some(i) = f.iter().position(|&d| d == k) {
        return Some((0x70 + i as u8, if i < 10 { 0x3b + i as u8 } else { 0x57 + (i as u8 - 10) }));
    }
    Some(match k {
        Escape => (0x1b, 0x01),
        Enter => (0x0d, 0x1c),
        NumpadEnter => (0x0d, 0x1c),
        Space => (0x20, 0x39),
        Tab => (0x09, 0x0f),
        Backspace => (0x08, 0x0e),
        ShiftLeft => (0x10, 0x2a),
        ShiftRight => (0x10, 0x36),
        ControlLeft | ControlRight => (0x11, 0x1d),
        AltLeft | AltRight => (0x12, 0x38),
        ArrowLeft => (0x25, 0x4b),
        ArrowUp => (0x26, 0x48),
        ArrowRight => (0x27, 0x4d),
        ArrowDown => (0x28, 0x50),
        Insert => (0x2d, 0x52),
        Delete => (0x2e, 0x53),
        Home => (0x24, 0x47),
        End => (0x23, 0x4f),
        PageUp => (0x21, 0x49),
        PageDown => (0x22, 0x51),
        NumpadAdd => (0x6b, 0x4e),
        NumpadSubtract => (0x6d, 0x4a),
        NumpadMultiply => (0x6a, 0x37),
        NumpadDivide => (0x6f, 0x35),
        NumpadDecimal => (0x6e, 0x53),
        Minus => (0xbd, 0x0c),
        Equal => (0xbb, 0x0d),
        Comma => (0xbc, 0x33),
        Period => (0xbe, 0x34),
        Slash => (0xbf, 0x35),
        Semicolon => (0xba, 0x27),
        Quote => (0xde, 0x28),
        BracketLeft => (0xdb, 0x1a),
        BracketRight => (0xdd, 0x1b),
        Backslash => (0xdc, 0x2b),
        Backquote => (0xc0, 0x29),
        Pause => (0x13, 0x45),
        _ => return None,
    })
}
