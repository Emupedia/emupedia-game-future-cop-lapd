//! Turning with the mouse (ours): while a mission holds the mouse (the desktop keeps it in the
//! window, a page captures it), its movement to the side turns player 1's robot by as much as
//! it moved (`dinput::robot_physics`). Not in a network game, whose computers tell each other
//! only the keys, and not while the map is up.
//!
//! The mouse's buttons do actions too, beside the keys (`gamepad::binding_down`): bound on the
//! game's Keyboard screen (a press for the chosen box) or on the page's bar. An older binding of
//! a button as an action's only key (controls.txt, "Keyboard: Mouse L") works as before.

use super::advapi32;
use crate::host::time::Instant;
use std::sync::Mutex;
use std::time::Duration;

/// Preferences' choices: percent of one step of the 4096 a turn has for a count of the mouse
/// (100: a whole turn for 4096 counts), 0 off. REG_DWORD `MouseTurning`.
pub const CHOICES: [u32; 11] = [0, 25, 50, 75, 100, 125, 150, 200, 250, 300, 400];
const DEFAULT: u32 = 100;
/// Movement older than this is from a pause or a loading screen: it turns nothing.
const STALE: Duration = Duration::from_millis(250);
/// The most one of the game's frames turns: a quarter.
const MOST: i32 = 1024;

/// The movement to the side since the robot last took it.
#[derive(Default)]
struct Motion {
    counts: f32,
    /// what was less than a whole step last time
    rest: f32,
    taken: Option<Instant>,
}

impl Motion {
    fn moved(&mut self, counts: f32) {
        self.counts += counts;
    }

    /// The turn for the movement since the last call, in the game's 4096 a turn.
    fn take(&mut self, now: Instant, percent: u32) -> i32 {
        let counts = std::mem::take(&mut self.counts);
        let stale = self.taken.replace(now).is_none_or(|before| now.saturating_duration_since(before) > STALE);
        if stale || percent == 0 {
            self.rest = 0.0;
            return 0;
        }
        let steps = counts * percent as f32 / 100.0 + self.rest;
        let turn = steps.trunc();
        self.rest = steps - turn;
        (turn as i32).clamp(-MOST, MOST)
    }
}

static MOTION: Mutex<Motion> = Mutex::new(Motion { counts: 0.0, rest: 0.0, taken: None });

/// The window system: the held mouse went `counts` to the right (left: less than 0).
pub fn moved(counts: f32) {
    MOTION.lock().unwrap_or_else(|e| e.into_inner()).moved(counts);
}

/// The turn for this frame of the game.
pub fn take() -> i32 {
    let percent = if used() { percent() } else { 0 };
    MOTION.lock().unwrap_or_else(|e| e.into_inner()).take(Instant::now(), percent)
}

/// The Mouse screen's "Use Mouse" (REG_DWORD `UseMouse`, on until switched off): off, the mouse
/// neither turns the robot nor does an action in a mission; the menus keep it.
pub fn used() -> bool {
    advapi32::value("", "UseMouse").and_then(|(_, d)| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?))) != Some(0)
}

/// Its "Ok" or the page's "Steer with": kept, and used at once.
pub fn set_used(on: bool) {
    advapi32::set_value("", "UseMouse", 4, &(on as u32).to_le_bytes());
}

/// The setting in effect.
pub fn percent() -> u32 {
    advapi32::value("", "MouseTurning")
        .and_then(|(_, d)| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?)))
        .map_or(DEFAULT, |p| p.min(CHOICES[CHOICES.len() - 1]))
}

/// Preferences' "Ok" or the page's bar: kept, and used from the next frame on.
pub fn set_percent(percent: u32) {
    advapi32::set_value("", "MouseTurning", 4, &percent.to_le_bytes());
}

// ---- the buttons, beside the keys ----------------------------------------------------------------

/// The mouse's buttons by their virtual keys: left, right, middle, back, forward.
pub const BUTTON_KEYS: [u32; 5] = [0x01, 0x02, 0x04, 0x05, 0x06];
/// What each button does beside the keys: a player (0, 1) times 15 plus an action (the game's
/// order: controls.txt's 14, then Transform), None nothing.
pub type Buttons = [Option<u8>; 5];
/// Out of the box, player 1's: left fires the gun, right the heavy weapon, middle the special one.
pub const DEFAULT_BUTTONS: Buttons = [Some(4), Some(12), Some(6), None, None];

/// Their names beside a key on the Keyboard screen.
const BUTTON_NAMES: [&str; 5] = ["Mouse L", "Mouse R", "Mouse M", "Mouse 4", "Mouse 5"];

/// As kept in the registry: a number or "-" a button.
fn format(buttons: Buttons) -> String {
    buttons.map(|b| b.map_or("-".into(), |a| a.to_string())).join(",")
}

/// `format`'s text read; what is no action is nothing.
fn parse(text: &str) -> Buttons {
    let mut parts = text.split(',');
    std::array::from_fn(|_| parts.next().and_then(|p| p.trim().parse().ok()).filter(|&a| a < 30))
}

/// `button` (0...4) does `action` now; asked again for what it does, it does nothing.
pub fn toggle(buttons: &mut Buttons, button: usize, action: u8) {
    buttons[button] = (buttons[button] != Some(action)).then_some(action);
}

/// Whether a button of `action` is held (`down`: a virtual key's state).
pub fn held(buttons: Buttons, action: u8, down: impl Fn(u32) -> bool) -> bool {
    buttons.iter().zip(BUTTON_KEYS).any(|(&b, vk)| b == Some(action) && down(vk))
}

/// A key's text on the Keyboard screen with the buttons that do `action` beside it (the key
/// alone, without "Keyboard:"); None when none does.
pub fn beside(buttons: Buttons, action: u8, key: &str) -> Option<String> {
    let names: Vec<_> = buttons.iter().zip(BUTTON_NAMES).filter(|&(&b, _)| b == Some(action)).map(|(_, name)| name).collect();
    (!names.is_empty()).then(|| format!("{} + {}", key.strip_prefix("Keyboard: ").unwrap_or(key), names.join(" + ")))
}

/// The buttons in effect (REG_SZ `MouseButtons`).
pub fn buttons() -> Buttons {
    advapi32::value("", "MouseButtons").map_or(DEFAULT_BUTTONS, |(_, d)| parse(&String::from_utf8_lossy(d.strip_suffix(&[0]).unwrap_or(&d))))
}

/// Kept, and used at once.
pub fn set_buttons(buttons: Buttons) {
    let mut text = format(buttons).into_bytes();
    text.push(0);
    advapi32::set_value("", "MouseButtons", 1, &text);
}

/// The buttons as the open Keyboard screen has them: kept at its "Ok" only.
static EDIT: Mutex<Option<Buttons>> = Mutex::new(None);

/// The Keyboard screen opens.
pub fn edit_start() {
    let now = buttons();
    *EDIT.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
}

/// A button (by its virtual key) pressed there for `action`.
pub fn edit_press(vk: u32, action: u8) {
    let mut edit = EDIT.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(buttons), Some(button)) = (edit.as_mut(), BUTTON_KEYS.iter().position(|&k| k == vk)) {
        toggle(buttons, button, action);
    }
}

/// What the screen shows.
pub fn shown() -> Buttons {
    let edit = *EDIT.lock().unwrap_or_else(|e| e.into_inner());
    edit.unwrap_or_else(buttons)
}

/// The screen's "Ok".
pub fn edit_save() {
    let edited = EDIT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(edited) = edited {
        set_buttons(edited);
    }
}

#[cfg(test)]
mod tests {
    use super::{Buttons, DEFAULT_BUTTONS, MOST, Motion, beside, format, held, parse, toggle};

    #[test]
    fn a_button_does_one_thing_and_a_second_press_frees_it() {
        let mut buttons = DEFAULT_BUTTONS;
        toggle(&mut buttons, 1, 7); // the right button: jump instead of the heavy weapon
        assert_eq!(buttons, [Some(4), Some(7), Some(6), None, None]);
        toggle(&mut buttons, 3, 7); // and the back button too
        assert_eq!(buttons[3], Some(7));
        toggle(&mut buttons, 1, 7); // the right button again: free
        assert_eq!(buttons, [Some(4), None, Some(6), Some(7), None]);
    }

    #[test]
    fn the_kept_text_reads_back() {
        let buttons: Buttons = [Some(4), None, Some(29), None, Some(0)];
        assert_eq!(format(buttons), "4,-,29,-,0");
        assert_eq!(parse(&format(buttons)), buttons);
        assert_eq!(parse("4,30,x,,2,9"), [Some(4), None, None, None, Some(2)]);
    }

    #[test]
    fn an_action_is_held_by_any_of_its_buttons() {
        let buttons: Buttons = [Some(4), Some(4), Some(6), None, None];
        assert!(held(buttons, 4, |vk| vk == 0x02));
        assert!(held(buttons, 6, |vk| vk == 0x04));
        assert!(!held(buttons, 4, |vk| vk == 0x04));
        assert!(!held(buttons, 7, |_| true), "an action without a button");
    }

    #[test]
    fn the_keyboard_screen_names_the_button_beside_the_key() {
        let buttons: Buttons = [Some(4), Some(4), Some(6), Some(20), None];
        assert_eq!(beside(buttons, 4, "Keyboard: J").as_deref(), Some("J + Mouse L + Mouse R"));
        assert_eq!(beside(buttons, 20, "Keyboard: Space").as_deref(), Some("Space + Mouse 4"));
        assert_eq!(beside(buttons, 7, "Keyboard: Z"), None);
    }
    use crate::host::time::Instant;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(27);

    /// A mouse already taken once, and the time of the next frame.
    fn running() -> (Motion, Instant) {
        let mut mouse = Motion::default();
        let start = Instant::now();
        mouse.take(start, 100);
        (mouse, start + FRAME)
    }

    #[test]
    fn the_robot_turns_as_far_as_the_mouse_went_once() {
        let (mut mouse, now) = running();
        mouse.moved(120.0);
        mouse.moved(-20.0);
        assert_eq!(mouse.take(now, 100), 100);
        assert_eq!(mouse.take(now + FRAME, 100), 0);
        mouse.moved(-300.0);
        assert_eq!(mouse.take(now + 2 * FRAME, 50), -150);
    }

    #[test]
    fn slow_movement_adds_up() {
        let (mut mouse, mut now) = running();
        let mut turned = 0;
        for _ in 0..8 {
            mouse.moved(1.0);
            turned += mouse.take(now, 25);
            now += FRAME;
        }
        assert_eq!(turned, 2);
    }

    #[test]
    fn movement_from_a_pause_turns_nothing() {
        let (mut mouse, now) = running();
        mouse.moved(500.0);
        assert_eq!(mouse.take(now + Duration::from_secs(3), 100), 0);
        mouse.moved(10.0);
        assert_eq!(mouse.take(now + Duration::from_secs(3) + FRAME, 100), 10, "and the next counts again");
    }

    #[test]
    fn off_turns_nothing_and_a_jerk_is_bounded() {
        let (mut mouse, now) = running();
        mouse.moved(500.0);
        assert_eq!(mouse.take(now, 0), 0);
        assert_eq!(mouse.take(now + FRAME, 100), 0, "nothing is saved up while it is off");
        mouse.moved(-9000.0);
        assert_eq!(mouse.take(now + 2 * FRAME, 100), -MOST);
    }
}
