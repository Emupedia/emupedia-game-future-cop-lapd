//! The running game's settings for the browser's bar (`wasm/web/shell-config.js`): the renderer,
//! the volumes, the frame rate, the mouse (used or not, how far it turns) and the key and mouse button bindings. The page reads a snapshot the game's thread takes at its
//! message pumps and queues changes, which that thread applies there with the game's own
//! functions (game code cannot run from a page event: it could not pause). A change waits while
//! the game's own dialog for it is open, so that the dialog's "Ok" does not undo it.

use super::{advapi32, dialog, fps, game_dir, gamepad, guest_call, mem, mouse};
use crate::rt::{Cpu, EAX, ESP, call_original};
use crate::ver::Us;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Effects, music and movie volume (0...127) in the menu's progress, and the game's functions
/// that apply each; 0x408e70 writes all three to the registry.
const VOLUMES: Us = Us(0x511e25);
const APPLY_VOLUME: [Us; 3] = [Us(0x4329f0), Us(0x432a20), Us(0x432a70)];
const WRITE_VOLUMES: Us = Us(0x408e70);
/// The players' binding tables, 0x80 bytes apart: 15 (device, key) pairs, device 0 the keyboard.
const BINDINGS: Us = Us(0x511c20);
const TABLE_SIZE: u32 = 0x80;
const ACTIONS: usize = 15;
const PROFILE_CHOICES: Us = Us(0x4a01b0);
const CONTROLS_DEFAULT: Us = Us(0x417aa0);
const CONTROLS_SAVE: Us = Us(0x417bc0);
/// The game's state (8 a paused mission, 0 also the menu), and the byte that says the menu is up.
const GAME_STATE: Us = Us(0x511fb8);
const MENU_UP: Us = Us(0x499a9c);
/// The mission loop's reader of the pause key (in 0x407d70, `after_frame`): 0x4465c0(buttons,
/// state), where state is the key's bit and its phase; phase 0 is "just pressed".
pub const BUTTON_STATE: Us = Us(0x4465c0);
const PAUSE_KEY: Us = Us(0x4996e0);
/// The pause menu (returns 1: leave the mission; else resume).
pub const PAUSE_BAR: Us = Us(0x4040b0);
/// Below 0: not a network game.
const NETWORK_GAME: Us = Us(0x511fa0);
/// The game's dialogs that hold a copy of what they set.
const AUDIO: u32 = 152;
const PREFERENCES: u32 = 101;
const CONTROLLER: u32 = gamepad::CONTROLLER;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// 0 effects, 1 music, 2 movies; 0...127.
    Volume { which: u8, value: u8 },
    /// None: the screen's.
    FrameRate(Option<u32>),
    /// Percent, 0 off (`mouse.rs`).
    MouseTurn(u32),
    /// Whether a mission uses the mouse at all ("Steer with").
    UseMouse(bool),
    /// The action's keyboard key (a virtual key, 0: none).
    Bind { player: u8, action: u8, key: u8 },
    ResetKeys,
    /// The action (player * 15 + action, `mouse.rs`) of a mouse button (0...4), None: nothing.
    MouseBind { button: u8, action: Option<u8> },
    /// 0 the software renderer, 1 the 3D one.
    Renderer(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    /// 0 the software renderer, 1 the 3D one
    pub renderer: u8,
    /// effects, music, movies
    pub volumes: [u8; 3],
    /// None: the screen's
    pub frame_rate: Option<u32>,
    /// percent, 0 off
    pub mouse_turn: u32,
    pub use_mouse: bool,
    /// the action of each mouse button, beside the keys
    pub mouse: mouse::Buttons,
    /// by player and action: the virtual key; 0 none, or a joystick's
    pub keys: [[u8; ACTIONS]; 2],
}

static PENDING: Mutex<Vec<Change>> = Mutex::new(Vec::new());
static SNAPSHOT: Mutex<Option<State>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The key to the action, and away from every other one (a key does one thing).
pub fn bind(keys: &mut [[u8; ACTIONS]; 2], player: usize, action: usize, key: u8) {
    if key != 0 {
        for k in keys.iter_mut().flatten() {
            if *k == key {
                *k = 0;
            }
        }
    }
    keys[player][action] = key;
}

/// The settings with what is waiting shown as done.
pub fn overlay(mut state: State, pending: &[Change]) -> State {
    for change in pending {
        match *change {
            Change::Renderer(renderer) => state.renderer = renderer.min(1),
            Change::Volume { which, value } if which < 3 => state.volumes[which as usize] = value,
            Change::FrameRate(rate) => state.frame_rate = rate,
            Change::MouseTurn(percent) => state.mouse_turn = percent,
            Change::UseMouse(on) => state.use_mouse = on,
            Change::MouseBind { button, action } if button < 5 => state.mouse[button as usize] = action.filter(|&a| a < 30),
            Change::ResetKeys => state.mouse = mouse::DEFAULT_BUTTONS,
            Change::Bind { player, action, key } if player < 2 && (action as usize) < ACTIONS => bind(&mut state.keys, player as usize, action as usize, key),
            _ => {}
        }
    }
    state
}

/// Whether the change can be applied now: not while the game's dialog for it is open, and the
/// renderer only while nothing is being drawn (`idle`: the menu, a paused mission).
pub fn due(change: &Change, dialog_open: impl Fn(u32) -> bool, idle: bool) -> bool {
    if matches!(change, Change::Renderer(_)) && !idle {
        return false;
    }
    !dialog_open(match change {
        Change::Volume { .. } => AUDIO,
        Change::FrameRate(_) | Change::Renderer(_) => PREFERENCES,
        Change::MouseTurn(_) | Change::UseMouse(_) => dialog::extend::MOUSE_SCREEN,
        Change::Bind { .. } | Change::ResetKeys | Change::MouseBind { .. } => CONTROLLER,
    })
}

/// Whether a renderer other than the one in use (`three_d`) is waiting to take over.
fn other_renderer(pending: &[Change], three_d: bool) -> bool {
    let chosen = pending.iter().rev().find_map(|change| match *change {
        Change::Renderer(renderer) => Some(renderer != 0),
        _ => None,
    });
    chosen.is_some_and(|chosen| chosen != three_d)
}

/// The pause under way is ours, for the renderer alone: no menu, and the game goes on at once.
static BY_ITSELF: AtomicBool = AtomicBool::new(false);

/// Whether the game is paused by us, to change its renderer.
pub fn switching() -> bool {
    BY_ITSELF.load(Ordering::Relaxed)
}

/// The hook of 0x4465c0. The game closes and opens its renderer only around a pause, so another
/// one chosen while a mission is played has it pause: the pause key reads as just pressed, the
/// change is applied at the pause's own message pump, and the menu is passed over
/// (`pause_bar_open`).
pub fn button_state(c: &mut Cpu) {
    let state = mem().rd32(c.r[ESP] + 8);
    call_original(c, BUTTON_STATE.at());
    if state != PAUSE_KEY.at() {
        return;
    }
    let m = mem();
    // (a press of the player's own pauses as ever; a network game's pause would stop the others)
    let ours = m.rd32(state + 4) != 0
        && m.rd32(GAME_STATE.at()) == 4
        && (m.rd32(NETWORK_GAME.at()) as i32) < 0
        && other_renderer(&lock(&PENDING), dialog::extend::three_d());
    if ours {
        m.wr32(state + 4, 0);
    }
    BY_ITSELF.store(ours, Ordering::Relaxed);
}

/// The hook of 0x4040b0: our own pause has no menu, and resumes.
pub fn pause_bar_open(c: &mut Cpu) {
    if !switching() {
        return call_original(c, PAUSE_BAR.at());
    }
    apply(c);
    c.r[EAX] = 0;
    c.r[ESP] += 4;
}

/// A change from the page, applied at the game's next pump.
pub fn push(change: Change) {
    lock(&PENDING).push(change);
}

/// The game's thread, at a message pump: what is due is applied, and the snapshot taken.
pub fn apply(c: &mut Cpu) {
    let state = mem().rd32(GAME_STATE.at());
    let idle = state == 8 || (state == 0 && mem().rd8(MENU_UP.at()) != 0);
    let now: Vec<Change> = {
        let mut pending = lock(&PENDING);
        let (now, later) = pending.drain(..).partition(|change| due(change, dialog::is_open, idle));
        *pending = later;
        now
    };
    for change in now {
        perform(c, change);
    }
    take_snapshot();
}

fn pair(player: usize, action: usize) -> u32 {
    BINDINGS.at() + TABLE_SIZE * player as u32 + 8 * action as u32
}

/// The keyboard keys of both tables.
fn bound_keys() -> [[u8; ACTIONS]; 2] {
    let m = mem();
    std::array::from_fn(|p| std::array::from_fn(|a| if m.rd32(pair(p, a)) == 0 { m.rd32(pair(p, a) + 4) as u8 } else { 0 }))
}

fn volumes() -> [u8; 3] {
    std::array::from_fn(|k| mem().rd8(VOLUMES.at() + k as u32))
}

fn take_snapshot() {
    let mut snapshot = lock(&SNAPSHOT);
    // (while the Controller dialog is open the tables may hold the gamepad's bindings)
    let keys = match *snapshot {
        Some(before) if dialog::is_open(CONTROLLER) => before.keys,
        _ => bound_keys(),
    };
    let frame_rate = fps::stored().filter(|&f| f != fps::UNLIMITED);
    *snapshot = Some(State { renderer: dialog::extend::three_d() as u8, volumes: volumes(), frame_rate, mouse_turn: mouse::percent(), use_mouse: mouse::used(), mouse: mouse::buttons(), keys });
}

fn perform(c: &mut Cpu, change: Change) {
    match change {
        Change::Renderer(renderer) => dialog::extend::use_renderer(c, renderer != 0),
        Change::Volume { which, value } if which < 3 => {
            let value = value.min(127);
            mem().wr8(VOLUMES.at() + which as u32, value);
            guest_call(c, APPLY_VOLUME[which as usize].at(), &[value as u32]);
            let all = volumes().map(u32::from);
            guest_call(c, WRITE_VOLUMES.at(), &all);
            advapi32::save();
        }
        Change::FrameRate(Some(rate)) if fps::CHOICES.contains(&rate) => fps::set_chosen(rate),
        Change::FrameRate(None) => fps::unset(),
        Change::MouseTurn(percent) => {
            mouse::set_percent(percent.min(mouse::CHOICES[mouse::CHOICES.len() - 1]));
            advapi32::save();
        }
        Change::UseMouse(on) => {
            mouse::set_used(on);
            advapi32::save();
        }
        Change::Bind { player, action, key } if player < 2 && (action as usize) < ACTIONS => {
            let before = bound_keys();
            let mut keys = before;
            bind(&mut keys, player as usize, action as usize, key);
            let m = mem();
            for (p, (now, was)) in keys.iter().zip(before).enumerate() {
                // (only the pairs that changed: a joystick's binding stays as it is)
                for a in (0..ACTIONS).filter(|&a| now[a] != was[a]) {
                    m.wr32(pair(p, a), 0);
                    m.wr32(pair(p, a) + 4, now[a] as u32);
                }
            }
            guest_call(c, CONTROLS_SAVE.at(), &[]);
        }
        Change::MouseBind { button, action } if button < 5 => {
            let mut buttons = mouse::buttons();
            buttons[button as usize] = action.filter(|&a| a < 30);
            mouse::set_buttons(buttons);
        }
        Change::ResetKeys => {
            mouse::set_buttons(mouse::DEFAULT_BUTTONS);
            // as at a first start: the first profile, no controls.txt
            mem().wr32(PROFILE_CHOICES.at(), 0);
            mem().wr32(PROFILE_CHOICES.at() + 4, 0);
            let _ = crate::host::fs::remove_file(game_dir().join("controls.txt"));
            guest_call(c, CONTROLS_DEFAULT.at(), &[]);
            guest_call(c, CONTROLS_SAVE.at(), &[]);
        }
        _ => {}
    }
}

/// The settings as JSON, with what is waiting; None before the game's first pump.
pub fn state() -> Option<String> {
    let now = (*lock(&SNAPSHOT))?;
    let s = overlay(now, &lock(&PENDING));
    let list = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    let rate = s.frame_rate.map_or("null".into(), |f| f.to_string());
    let buttons = s.mouse.map(|a| a.map_or("-1".into(), |a| a.to_string())).join(",");
    let renderer = s.renderer;
    Some(format!("{{\"renderer\":{renderer},\"volumes\":[{}],\"frameRate\":{rate},\"mouseTurn\":{},\"useMouse\":{},\"mouse\":[{buttons}],\"keys\":[[{}],[{}]]}}", list(&s.volumes), s.mouse_turn, s.use_mouse, list(&s.keys[0]), list(&s.keys[1])))
}

#[cfg(test)]
mod tests {
    use super::{Change, State, bind, due, other_renderer, overlay};

    #[test]
    fn a_key_does_one_thing() {
        let mut keys = [[0u8; 15]; 2];
        bind(&mut keys, 0, 0, 38);
        bind(&mut keys, 1, 3, 38);
        assert_eq!((keys[0][0], keys[1][3]), (0, 38));
    }

    #[test]
    fn the_state_shows_what_is_waiting() {
        let now = State { renderer: 1, volumes: [10, 20, 30], frame_rate: Some(60), mouse_turn: 100, use_mouse: true, mouse: [None; 5], keys: [[0; 15]; 2] };
        let shown = overlay(now, &[Change::Volume { which: 1, value: 99 }, Change::FrameRate(None), Change::MouseTurn(0)]);
        assert_eq!(shown.volumes, [10, 99, 30]);
        assert_eq!(shown.frame_rate, None);
        assert_eq!(shown.mouse_turn, 0);
        let shown = overlay(now, &[Change::MouseBind { button: 1, action: Some(7) }, Change::MouseBind { button: 9, action: Some(1) }]);
        assert_eq!(shown.mouse, [None, Some(7), None, None, None]);
        assert_eq!(overlay(now, &[Change::ResetKeys]).mouse, crate::platform::mouse::DEFAULT_BUTTONS);
        assert!(!overlay(now, &[Change::UseMouse(false)]).use_mouse);
    }

    #[test]
    fn a_change_waits_for_its_own_dialog() {
        let key = Change::Bind { player: 0, action: 0, key: 73 };
        assert!(!due(&key, |t| t == 113, false) && due(&key, |t| t == 152, false));
        assert!(!due(&Change::ResetKeys, |t| t == 113, false));
        assert!(!due(&Change::Volume { which: 0, value: 1 }, |t| t == 152, false));
        assert!(!due(&Change::FrameRate(None), |t| t == 101, false));
        // the mouse's are the Mouse screen's
        for change in [Change::MouseTurn(50), Change::UseMouse(false)] {
            assert!(!due(&change, |t| t == crate::platform::dialog::extend::MOUSE_SCREEN, false));
            assert!(due(&change, |t| t == 101, false));
        }
    }

    #[test]
    fn another_renderer_chosen_is_waiting() {
        let pick = Change::Renderer;
        assert!(other_renderer(&[pick(1)], false), "software in use, WebGL 2 chosen");
        assert!(other_renderer(&[pick(0), Change::FrameRate(None)], true));
        assert!(!other_renderer(&[pick(0)], false), "the one in use");
        assert!(!other_renderer(&[pick(1), pick(0)], false), "chosen and taken back");
        assert!(!other_renderer(&[Change::FrameRate(None)], false));
    }

    #[test]
    fn the_renderer_changes_while_nothing_is_drawn() {
        let software = Change::Renderer(0);
        // (the game's state 8: a paused mission; 0 with the menu up)
        assert!(due(&software, |_| false, true));
        assert!(!due(&software, |_| false, false), "not in the middle of a mission's picture");
        assert!(!due(&software, |t| t == 101, true), "not under Preferences, whose Ok would undo it");
    }
}
