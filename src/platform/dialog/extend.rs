//! Our own settings inside the game's dialogs. For each dialog (by template id):
//! - `adjust` changes the template before the dialog is built: add our controls (ids from
//!   `FIRST_OURS`), move the game's, make the dialog larger;
//! - `init` runs after the game's WM_INITDIALOG: fill our controls, hide game controls;
//! - `command` handles clicks on our controls (the game's procedure never sees them), and
//!   may name a dialog to open on top;
//! - `ok` runs when the dialog's OK button is pressed: save our settings.
//!
//! Settings are REG_DWORD/REG_SZ values under the game's own key (`advapi32::FCOP_KEY`).

use crate::ver::Us;
use std::sync::atomic::{AtomicI32, Ordering};
use super::template::{Class, Item, Template};
use super::{Dialog, FIRST_OURS, Kind};
use crate::platform::{advapi32, mem};
use crate::{platform::guest_call, rt::Cpu, rt::ESP};

/// The Preferences dialog and the game's procedure for it.
pub(super) const PREFERENCES: u32 = 101;
const PREFERENCES_PROC: Us = Us(0x402030);
/// Its "Processor Select" label and combo box (the game hides them): our renderer choice goes there.
const PROCESSOR_LABEL: u32 = 1111;
const PROCESSOR_COMBO: u32 = 1023;

/// Its Display Mode list (the game's resolutions up to 1280x960): with Glide, our list of the
/// display's modes takes its place (`display.rs`).
const DISPLAY_MODE: u32 = 1021;
/// Its FullScreen box (the game hides it with Glide): ours goes there.
const GAME_FULLSCREEN: u32 = 1012;
/// Its "Texture Coloring" box, the software renderer's.
const GAME_COLORING: u32 = 1014;
/// Its "Filtering" box in the 3DFX Options group: our "Widescreen" box goes next to it.
const FILTERING: u32 = 1013;
/// Its 3DFX Options group: our frame rate, texture filtering and anti-aliasing go below it.
const OPTIONS_GROUP: u32 = 1125;
/// From a label down to the list it names (its height: nothing between them), so that the space
/// is seen between one setting and the next.
const LIST_BELOW: i32 = 8;
/// Preferences from the pause menu: from one label of its left column to the next.
const PAUSED_ROW: i32 = 21;
/// Its OK and Cancel buttons: they move down a row for ours.
const OK: u32 = 1001;
const CANCEL: u32 = 1002;
/// The Controller screen's own (the Keyboard and the Gamepad one).
const CONTROLLER_OK: u32 = 1027;
const CONTROLLER_CANCEL: u32 = 1028;
/// Its boxes by player and action (the game's order, as its profile_apply 0x403380 lists them;
/// Transform is ours).
const KEY_BOXES: [[u32; 15]; 2] = [
    [0x406, 0x407, 0x3ff, 0x408, 0x409, 0x419, 0x41d, 0x414, 0x428, 0x429, 0x423, 0x420, 0x40a, 0x40d, TRANSFORM_BOXES[0]],
    [0x40b, 0x40e, 0x402, 0x411, 0x412, 0x41c, 0x41f, 0x417, 0x42a, 0x42b, 0x425, 0x422, 0x413, 0x410, TRANSFORM_BOXES[1]],
];

/// The player times 15 plus the action of the Controller screen's box `id`.
pub fn key_box(id: u32) -> Option<u8> {
    KEY_BOXES.iter().flatten().position(|&b| b == id).map(|k| k as u8)
}

/// A control's text as it is drawn: a key box of the Keyboard screen names the mouse buttons
/// that do its action beside the key (`mouse.rs`).
pub(super) fn drawn_text(template: u32, id: u32, text: &str) -> Option<String> {
    if template != crate::platform::gamepad::CONTROLLER || crate::platform::gamepad::editing() {
        return None;
    }
    crate::platform::mouse::beside(crate::platform::mouse::shown(), key_box(id)?, text)
}
/// Its "Display Mode" label, "* Only supported in a window" note, Controller Configuration and
/// Audio buttons: hidden when it is opened from the pause bar (which has Audio and Controls).
const DISPLAY_MODE_LABEL: u32 = 1155;
const WINDOW_NOTE: u32 = 1110;
const CONTROLLER_BUTTON: u32 = 1099;
const AUDIO_BUTTON: u32 = 1100;
/// Audio Controls and its OK/Cancel buttons.
const AUDIO: u32 = 152;
const AUDIO_PROC: Us = Us(0x402930);
const AUDIO_OK: u32 = 1104;
const AUDIO_CANCEL: u32 = 1105;
/// Controller dialog: each player's Transform binding (`transform.rs`), boxes as the game's.
pub const TRANSFORM_BOXES: [u32; 2] = [FIRST_OURS + 46, FIRST_OURS + 47];
/// The game's Camera Key boxes, label and the y of the row below them.
const CAMERA_BOXES: [u32; 2] = [1065, 1067];
const CAMERA_LABEL: u32 = 1063;
const TRANSFORM_Y: i32 = 224;
/// Track checkbox IDs fit within the dialog's reserved range for our controls.
const MENU_MUSIC_FIRST: u32 = FIRST_OURS + 48;
const MENU_MUSIC_LIMIT: usize = (MENU_AUDIO - MENU_MUSIC_FIRST) as usize;
/// Our menu of the main menu's Preferences, with a screen each as the pause menu has, and its
/// Mouse screen (the pause menu's too): dialogs of ours.
pub const MENU: u32 = FIRST_OURS + 1;
pub const MOUSE_SCREEN: u32 = FIRST_OURS + 2;
/// The menu's buttons for the game's Audio and Keyboard screens and for the Mouse screen.
const MENU_AUDIO: u32 = FIRST_OURS + 0xf6;
const MENU_KEYBOARD: u32 = FIRST_OURS + 0xf7;
const MENU_MOUSE: u32 = FIRST_OURS + 0xf8;
const USE_MOUSE: u32 = FIRST_OURS + 0xf9;
const RESOLUTION_LABEL: u32 = FIRST_OURS + 0xfa;
/// How far the mouse turns the robot (`mouse.rs`).
const MOUSE_TURN_LABEL: u32 = FIRST_OURS + 0xfb;
const MOUSE_TURN: u32 = FIRST_OURS + 0xfc;
/// Its gamma slider (shown with Glide); the game reads it only when Glide starts.
const GAMMA: u32 = 1118;
/// Its name above it, and "Min" and "Max" under it.
const GAMMA_LABEL: u32 = 1112;
const GAMMA_MIN: u32 = 1127;
const GAMMA_MAX: u32 = 1128;
/// The game's gamma: slider position * [GAMMA_SCALE] - [GAMMA_BASE] (doubles, as 0x43a540).
const GAMMA_SCALE: Us = Us(0x484678);
const GAMMA_BASE: Us = Us(0x484680);
/// Where the game keeps the Filtering box (byte, 1 at start) and the gamma slider's position
/// (dword, 0 at start). It never saves them: we do, as REG_DWORD `Filtering` / `Gamma`.
const FILTERING_ON: Us = Us(0x48c154);
const GAMMA_POS: Us = Us(0x511fc8);

/// At start, before the game runs: the saved Filtering and gamma back into the game's memory.
pub fn restore() {
    let dword = |name| advapi32::value("", name).and_then(|(_, d)| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?)));
    if let Some(on) = dword("Filtering") {
        mem().wr8(FILTERING_ON.at(), (on != 0) as u8);
    }
    if let Some(pos) = dword("Gamma") {
        mem().wr32(GAMMA_POS.at(), pos);
    }
}

/// The game's writers of its settings to the registry, which it calls as it ends (0x45b0f0):
/// the effects', music and movie volume (bytes at [VOLUMES]), and the rest.
#[cfg(target_arch = "wasm32")]
const WRITE_VOLUMES: Us = Us(0x408e70);
#[cfg(target_arch = "wasm32")]
const VOLUMES: Us = Us(0x511e25);
#[cfg(target_arch = "wasm32")]
const WRITE_SETTINGS: Us = Us(0x409020);

/// A dialog closed. A page never quits, which is when the game writes its settings: the same
/// writers run after the dialogs that set them, and the registry goes to its file (which the
/// page keeps).
#[cfg(target_arch = "wasm32")]
pub fn keep_settings(c: &mut Cpu, template: u32) {
    if matches!(template, PREFERENCES | AUDIO | MOUSE_SCREEN) {
        let volumes = [0, 1, 2].map(|k| mem().rd8(VOLUMES.at() + k) as u32);
        guest_call(c, WRITE_VOLUMES.at(), &volumes);
        guest_call(c, WRITE_SETTINGS.at(), &[]);
        advapi32::save();
    }
}

const RENDERER_LABEL: u32 = FIRST_OURS;
const RENDERER: u32 = FIRST_OURS + 1;
const WIDESCREEN: u32 = FIRST_OURS + 2;
const RESOLUTION: u32 = FIRST_OURS + 3;
const FULLSCREEN: u32 = FIRST_OURS + 4;
const FRAME_RATE_LABEL: u32 = FIRST_OURS + 5;
const FRAME_RATE: u32 = FIRST_OURS + 6;
const TEXTURES_LABEL: u32 = FIRST_OURS + 7;
const TEXTURES: u32 = FIRST_OURS + 8;
const MSAA_LABEL: u32 = FIRST_OURS + 9;
const MSAA: u32 = FIRST_OURS + 10;

/// The Join Network Game dialog: our host address goes below its Connection Status group,
/// its JOIN and CANCEL buttons move down.
const JOIN: u32 = 167;
const JOIN_STATUS: u32 = 1144;
const JOIN_BUTTON: u32 = 1139;
const JOIN_CANCEL: u32 = 1140;
const ADDRESS_GROUP: u32 = FIRST_OURS + 11;
const ADDRESS: u32 = FIRST_OURS + 12;

/// The pause bar (Abort, Resume, Audio, Controls in a row): our Video button opens
/// Preferences from it, the buttons get narrower to make room.
const PAUSE: u32 = 166;
const PAUSE_BUTTONS: [u32; 4] = [1138, 1137, 1139, 1140];
const VIDEO: u32 = FIRST_OURS + 13;
/// The pause menu's buttons: their width and the space between them, in dialog units.
const PAUSE_WIDE: i32 = 96;
const PAUSE_GAP: i32 = 4;
/// Its heading "Game Paused", and the rows it takes above the buttons.
pub(super) const PAUSED_LABEL: u32 = FIRST_OURS + 0xfd;
const PAUSE_HEADING: i32 = 14;

/// The Choose Controller Profile dialog: our "Xbox Controller" button below its Gravis
/// Gamepad button (`dinput::xbox_profile`).
const PROFILE: u32 = 165;
const GRAVIS: u32 = 1132;
const XBOX: u32 = FIRST_OURS + 14;
/// Below it: "DualSense (PS1)", the PlayStation version's layout (`dinput::ps1_profile`).
const PS1_PROFILE: u32 = FIRST_OURS + 35;
/// Its Keyboard button (hidden while the Controller dialog binds the gamepad).
const KEYBOARD_PROFILE: u32 = 1130;
/// Its Sidewinder and Gravis buttons (hidden while the Controller dialog binds keys).
const PAD_PROFILES: [u32; 2] = [1131, GRAVIS];

/// Our "Gamepad" buttons (Preferences, beside Controller Configuration; the pause bar, beside
/// Controls): the Controller dialog on the gamepad's own bindings (`gamepad.rs`).
const GAMEPAD: u32 = FIRST_OURS + 15;
/// Below the gamma slider in the 3DFX Options group, a row each (`light.rs`).
const COLORING: u32 = FIRST_OURS + 16;
const PS_COLORS: u32 = FIRST_OURS + 17;
const PS_SHADING: u32 = FIRST_OURS + 18;
const LIGHT_ROW: i32 = 12;
const LIGHT_ROWS: i32 = 3 * LIGHT_ROW;
/// The Advanced Graphics dialog (ours, no game procedure: `template`) for the new effects
/// (PLAN.md 2a), opened by the button below the lighting boxes in the 3DFX Options group.
pub const ADVANCED: u32 = FIRST_OURS;
const ADVANCED_BUTTON: u32 = FIRST_OURS + 19;
/// how much taller the 3DFX Options group gets for the button
const ADVANCED_ROWS: i32 = 16;
const AMBIENT_OCCLUSION: u32 = FIRST_OURS + 20;
const DYNAMIC_LIGHTS: u32 = FIRST_OURS + 21;
const SHADOWS: u32 = FIRST_OURS + 22;
const LIT_SMOKE: u32 = FIRST_OURS + 23;
const HEAT: u32 = FIRST_OURS + 24;
const BLOOM: u32 = FIRST_OURS + 25;
const PERSPECTIVE: u32 = FIRST_OURS + 26;
const TONEMAP_LABEL: u32 = FIRST_OURS + 27;
const TONEMAP: u32 = FIRST_OURS + 28;
/// the sun's shadow: Off / Screen-Space / Shadow Map (`SHADOWS`), the map's quality
const SHADOWS_LABEL: u32 = FIRST_OURS + 29;
const SHADOW_QUALITY_LABEL: u32 = FIRST_OURS + 30;
const SHADOW_QUALITY: u32 = FIRST_OURS + 31;
/// Right of the Frame Rate combo (`fps::vsync`).
const VSYNC: u32 = FIRST_OURS + 32;
/// Below the Frame Rate row: the frame rate display, off or in a corner (`stats.rs`).
const SHOW_FPS: u32 = FIRST_OURS + 33;
const SHOW_FPS_LABEL: u32 = FIRST_OURS + 0xfe;
/// Advanced Graphics: the 3D picture's depth test (`zbuffer.rs`).
const DEPTH_BUFFER: u32 = FIRST_OURS + 34;
/// Advanced Graphics: models' animations blended between their frames (`anim.rs`).
const SMOOTH_ANIMATIONS: u32 = FIRST_OURS + 45;
/// The Gamepad dialog: each player's vibration (`rumble.rs`), below that player's column.
const VIBRATION: [u32; 2] = [FIRST_OURS + 36, FIRST_OURS + 37];
/// Below them: Advanced Rumble (ours: explosions, firing).
const ADVANCED_RUMBLE: [u32; 2] = [FIRST_OURS + 38, FIRST_OURS + 39];
/// The Controller dialog's OK and Cancel (moved down with the dialog for the second row).
const CONTROLLER_OK_CANCEL: [u32; 2] = [1027, 1028];
/// The Gamepad dialog's top rows: which pad each player uses, the button pictures' style, the
/// switch to the second set of bindings.
const PLAYER_DEVICES: [u32; 2] = [FIRST_OURS + 40, FIRST_OURS + 41];
const GLYPH_STYLE: u32 = FIRST_OURS + 42;
pub const GAMEPAD_SECONDARY: u32 = FIRST_OURS + 44;
/// Preferences: skip the logo and intro videos at the start (`dshow::skip_intro`).
const SKIP_INTRO: u32 = FIRST_OURS + 43;
/// Preferences: light what a press of Action would work on (`highlight.rs`); the last of our
/// numbers, above the menu music's (and the labels of Show FPS and Game Paused).
const HIGHLIGHT: u32 = FIRST_OURS + 0xff;
/// The Controller dialog's "Player1" / "Player2 " titles.
const PLAYER_TITLES: [u32; 2] = [1025, 1154];

/// The Load / Save Game dialog: its combo box holds the slots, its text the save's name.
const LOAD_SAVE: u32 = 163;
/// the name of an unused slot (the game refuses it as a save's name): US, German, French version
const EMPTY_SLOT: [&str; 3] = ["-EMPTY-", "-LEER-", "-VIDE-"];
/// the title's word when saving ("Save Game", "SAUVEGARDER PARTIE", German "Speichern")
const SAVE_WORDS: [&str; 3] = ["save", "speicher", "sauve"];

/// A gamepad clicks control k (before the click): saving to an unused slot, which needs a
/// name the pad cannot type, gets "Save <slot>".
pub fn pad_click(d: &mut Dialog, k: usize) {
    let ok = matches!(d.controls[k].kind, Kind::Push { .. }) && d.controls[k].text.trim().eq_ignore_ascii_case("ok");
    // the game writes "Save Game" or "Load Game" into a static text at the top
    let saving = d.controls.iter().any(|c| {
        let t = c.text.to_ascii_lowercase();
        matches!(c.kind, Kind::Static) && SAVE_WORDS.iter().any(|w| t.contains(w))
    });
    if d.template != LOAD_SAVE || !ok || !saving {
        return;
    }
    for c in &mut d.controls {
        if let Kind::Combo { edit: true, sel, whole, .. } = &mut c.kind {
            let name = c.text.trim();
            if name.is_empty() || EMPTY_SLOT.contains(&name) {
                c.text = format!("Save {}", *sel + 1);
                *whole = false;
            }
        }
    }
}

/// What one of our controls asks the modal loop to do once the dialogs are unlocked.
#[derive(Clone, Debug)]
pub enum After {
    /// open a dialog on top (template, procedure)
    Open(u32, u32),
    /// call a game function (address, arguments)
    Call(u32, Vec<u32>),
    /// open the Controller dialog on the gamepad's bindings
    Gamepad,
    /// open one of our own dialogs (`template`)
    Ours(u32),
}

const VISIBLE: u32 = 0x1000_0000;
const TABSTOP: u32 = 0x0001_0000;

/// The renderers a player can choose: the registry's `Group` value of the game's key, and the
/// name shown (in a browser the game's 3D renderer draws with WebGL2).
const RENDERERS: &[(&str, &str)] = &[("Software", "Software"), ("3Dfx", if cfg!(target_arch = "wasm32") { "WebGL2" } else { "3Dfx" })];

/// One of our own dialogs, built here instead of from the EXE's resources.
pub fn template(id: u32) -> Template {
    match id {
        MENU => return menu(),
        MOUSE_SCREEN => return mouse_screen(),
        _ => debug_assert_eq!(id, ADVANCED),
    }
    let w = 190;
    let mut items = Vec::new();
    let mut add = |class, id, text: &str, style, rect| items.push(Item { class, id, text: text.into(), style: VISIBLE | style, ex_style: 0, rect });
    // the new effects, a box each (PLAN.md 2a)
    add(Class::Button, AMBIENT_OCCLUSION, "Ambient Occlusion", TABSTOP | 3, [7, 10, w - 14, 9]);
    add(Class::Button, DYNAMIC_LIGHTS, "Dynamic Lights", TABSTOP | 3, [7, 22, w - 14, 9]);
    add(Class::Button, LIT_SMOKE, "Lit Smoke (with Dynamic Lights)", TABSTOP | 3, [7, 34, w - 14, 9]);
    add(Class::Button, HEAT, "Heat Distortion", TABSTOP | 3, [7, 46, w - 14, 9]);
    add(Class::Button, BLOOM, "Bloom", TABSTOP | 3, [7, 58, w - 14, 9]);
    add(Class::Button, PERSPECTIVE, "Perspective-Correct Textures", TABSTOP | 3, [7, 70, w - 14, 9]);
    add(Class::Button, DEPTH_BUFFER, "Depth Buffer", TABSTOP | 3, [7, 82, w - 14, 9]);
    add(Class::Button, SMOOTH_ANIMATIONS, "Smooth Animations", TABSTOP | 3, [7, 94, w - 14, 9]);
    // the shadows (`shadows`) and the tone mapping curve (`tonemap`; a list's height is part
    // of its combo's)
    add(Class::Static, SHADOWS_LABEL, "Shadows", 0, [7, 112, 66, 8]);
    add(Class::ComboBox, SHADOWS, "", TABSTOP | 3, [76, 110, w - 83, 60]);
    // the map's quality only while the map is offered; the rows below move up without it
    let up = if crate::platform::shadows::MAP_OFFERED {
        add(Class::Static, SHADOW_QUALITY_LABEL, "Shadow Quality", 0, [7, 126, 66, 8]);
        add(Class::ComboBox, SHADOW_QUALITY, "", TABSTOP | 3, [76, 124, w - 83, 70]);
        0
    } else {
        14
    };
    add(Class::Static, TONEMAP_LABEL, "Tonemapping", 0, [7, 140 - up, 66, 8]);
    add(Class::ComboBox, TONEMAP, "", TABSTOP | 3, [76, 138 - up, w - 83, 70]);
    // OK (1, the default) and Cancel (2), bottom right
    add(Class::Button, 1, "OK", TABSTOP | 1, [w - 116, 158 - up, 50, 14]);
    add(Class::Button, 2, "Cancel", TABSTOP, [w - 57, 158 - up, 50, 14]);
    Template { style: 0x00c0_0000, title: "Advanced Graphics".into(), rect: [0, 0, w, 178 - up], font: None, items }
}

/// A button of a menu: in row `row` below its heading, `left` and `top` from the dialog's edges.
fn menu_place([left, top]: [i32; 2], height: i32, row: i32) -> [i32; 4] {
    [left, top + PAUSE_HEADING + row * (height + PAUSE_GAP), PAUSE_WIDE, height]
}

/// The main menu's Preferences: made as the pause menu, a button a screen, "Back" last (which
/// Esc takes too).
fn menu() -> Template {
    let (margin, height) = (7, 14);
    let item = |class, id, text: &str, style, rect| Item { class, id, text: text.into(), style: VISIBLE | style, ex_style: 0, rect };
    let mut items = vec![item(Class::Static, PAUSED_LABEL, "Preferences", 1, [margin, margin, PAUSE_WIDE, 8])];
    let buttons = [(VIDEO, "Video"), (MENU_AUDIO, "Audio"), (MENU_KEYBOARD, "Keyboard"), (MENU_MOUSE, "Mouse"), (GAMEPAD, "Gamepad"), (2, "Back")];
    for (row, (id, text)) in buttons.into_iter().enumerate() {
        // (default push buttons, as the pause menu's are drawn)
        items.push(item(Class::Button, id, text, TABSTOP | 1, menu_place([margin, margin], height, row as i32)));
    }
    let last = menu_place([margin, margin], height, 5);
    Template { style: 0, title: String::new(), rect: [0, 0, 2 * margin + PAUSE_WIDE, last[1] + height + margin], font: None, items }
}

/// The Mouse screen: whether a mission uses the mouse at all, and how far it turns.
fn mouse_screen() -> Template {
    let (w, column) = (129, 115);
    let item = |class, id, text: &str, style, rect| Item { class, id, text: text.into(), style: VISIBLE | style, ex_style: 0, rect };
    let items = vec![
        item(Class::Button, USE_MOUSE, "Use Mouse", TABSTOP | 3, [7, 22, column, 9]),
        item(Class::Static, MOUSE_TURN_LABEL, "Mouse Turning", 0, [7, 38, column, 8]),
        item(Class::ComboBox, MOUSE_TURN, "", TABSTOP | 3, [7, 38 + LIST_BELOW, column, 100]),
        item(Class::Button, 2, "Cancel", TABSTOP, [7, 62, 49, 14]),
        item(Class::Button, 1, "OK", TABSTOP | 1, [w - 56, 62, 49, 14]),
    ];
    Template { style: 0, title: "Mouse".into(), rect: [0, 0, w, 83], font: None, items }
}

/// The renderer chosen at Preferences' "Ok", until its dialog has gone: 0 software, 1 the 3D one,
/// -1 none.
static CHOSEN_RENDERER: AtomicI32 = AtomicI32::new(-1);
/// The game's renderer, picked from `Group` at its start (0x45adbb): 0 software, 1 the 3D one.
const RENDERER_IN_USE: Us = Us(0x511f90);
/// Set with it: the video mode is one of the 3D renderer's, and it is there.
const MODE_3D: Us = Us(0x512064);
const GLIDE_ON: Us = Us(0x511fa4);
/// Fetches the 3D renderer's functions from glide2x.dll (not 0: done), which the start does only
/// when it picks that renderer.
const GLIDE_LOAD: Us = Us(0x411680);

/// The 3D renderer is the one in use.
pub fn three_d() -> bool {
    mem().rd32(RENDERER_IN_USE.at()) != 0
}

/// A renderer chosen in Preferences takes over as they close.
pub fn switch_renderer(c: &mut Cpu) {
    let chosen = CHOSEN_RENDERER.swap(-1, Ordering::Relaxed);
    if chosen >= 0 {
        take_over(c, chosen == 1);
    }
}

/// The bar's choice: kept (`Group`) as Preferences keep theirs, and taken over.
pub fn use_renderer(c: &mut Cpu, three: bool) {
    let (value, _) = RENDERERS[three as usize];
    let mut v = value.as_bytes().to_vec();
    v.push(0);
    advapi32::set_value("", "Group", 1, &v);
    advapi32::save();
    take_over(c, three);
}

/// The game opens its renderer as each mission begins, and again after a pause: enough to set
/// what its start would have set for the other one.
fn take_over(c: &mut Cpu, three: bool) {
    let m = mem();
    if three_d() == three || (three && guest_call(c, GLIDE_LOAD.at(), &[]) == 0) {
        return;
    }
    m.wr32(RENDERER_IN_USE.at(), three as u32);
    m.wr8(MODE_3D.at(), three as u8);
    m.wr8(GLIDE_ON.at(), three as u8);
}

/// The functions that load a mission's texture pages. With the 3D renderer on they also write
/// each page into the buffer at `PAGE_BUFFER` (0x415700), from which it is uploaded at a mission's
/// start and again after every pause (0x415660). The game makes the buffer at its start (0x415be0)
/// and fills it only with the 3D renderer: a mission begun in software and switched in a pause
/// drew nothing textured, and a game started in software and switched wrote its pages over
/// address 0.
pub const PAGE_LOADERS: [Us; 3] = [Us(0x435a10), Us(0x4483d0), Us(0x451160)];
const PAGE_BUFFER: Us = Us(0x511fbc);
/// 14 pages of 256 x 256 16-bit texels.
const PAGE_BYTES: u32 = 14 << 17;
/// The game's malloc.
const MALLOC: Us = Us(0x477c80);

/// Of the loaders, the one (0x4483d0, in `PAGE_LOADERS`) that keeps its data for one renderer
/// only: its two pages of effects (the gun's flashes...) stay indexed for the software renderer
/// and become 16-bit for the 3D one. (Its colour tables, and the game's other pictures and text
/// colours, differ only on a 565 screen: ours is always 555, `ddraw.rs`.)
const EFFECT_LOADER: usize = 1;
/// Its two pages' addresses.
const EFFECT_PAGES: Us = Us(0x50e2d8);

/// Where the two indexed pages are in the loader's data: behind the effects' descriptors and
/// palettes.
fn effect_pages(data: u32) -> u32 {
    let m = mem();
    let count = (m.rd32(data + 8) as i32).max(0) as u32;
    let palettes = (0..count).fold(data + 12, |at, _| at + u32::from(m.rd8(at + 2)) * 8 + 4);
    palettes + count * 0x204 + 0x10
}

/// The pages as the loader makes them for the software renderer, after it made the 3D one's: the
/// 3D renderer has its textures by then and reads them no more.
fn for_software(indexed: &[u8]) {
    let m = mem();
    let pages = m.rd32(EFFECT_PAGES.at());
    if pages != 0 {
        m.slice(pages, indexed.len()).copy_from_slice(indexed);
        m.wr32(EFFECT_PAGES.at() + 4, pages + 0x10000);
    }
}

/// `PAGE_LOADERS[K]` run as with the 3D renderer on, so that either renderer can take over.
pub fn load_pages<const K: usize>(c: &mut Cpu) {
    let m = mem();
    // (its argument is where its data's address is; the pages are kept before it frees the data)
    let indexed = (K == EFFECT_LOADER).then(|| m.slice(effect_pages(m.rd32(m.rd32(c.r[ESP] + 4))), 0x20000).to_vec());
    if m.rd32(PAGE_BUFFER.at()) == 0 {
        let registers = c.r;
        let buffer = guest_call(c, MALLOC.at(), &[PAGE_BYTES]);
        c.r = registers;
        m.wr32(PAGE_BUFFER.at(), buffer);
    }
    let (renderer, glide) = (m.rd32(RENDERER_IN_USE.at()), m.rd8(GLIDE_ON.at()));
    if m.rd32(PAGE_BUFFER.at()) != 0 {
        m.wr32(RENDERER_IN_USE.at(), 1);
        m.wr8(GLIDE_ON.at(), 1);
    }
    let three = m.rd32(RENDERER_IN_USE.at()) != 0;
    crate::rt::call_original(c, PAGE_LOADERS[K].at());
    m.wr32(RENDERER_IN_USE.at(), renderer);
    m.wr8(GLIDE_ON.at(), glide);
    if let Some(indexed) = indexed.filter(|_| three) {
        for_software(&indexed);
    }
}

fn renderer() -> String {
    advapi32::value("", "Group")
        .map(|(_, d)| d.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect())
        .unwrap_or_else(|| "3Dfx".into())
}

pub fn adjust(template: u32, t: &mut Template) {
    let pad = crate::platform::gamepad::editing();
    if template == AUDIO {
        let choices = crate::platform::menumusic::choices();
        let count = choices.len().min(MENU_MUSIC_LIMIT);
        let rows = ((count + 1) / 2).max(1) as i32;
        let height = 20 + rows * 12;
        let y = t.items.iter().find(|i| i.id == AUDIO_OK).map_or(137, |i| i.rect[1]);
        for i in t.items.iter_mut().filter(|i| i.id == AUDIO_OK || i.id == AUDIO_CANCEL) {
            i.rect[1] += height;
        }
        t.rect[3] += height;
        t.items.push(Item { class: Class::Button, id: u32::MAX, text: "Menu music (random)".into(), style: VISIBLE | 7, ex_style: 0, rect: [7, y, t.rect[2] - 14, height - 4] });
        for (index, (name, _)) in choices.iter().take(count).enumerate() {
            let x = 14 + (index % 2) as i32 * ((t.rect[2] - 28) / 2);
            let row = (index / 2) as i32;
            t.items.push(Item { class: Class::Button, id: MENU_MUSIC_FIRST + index as u32, text: name.clone(), style: VISIBLE | TABSTOP | 3, ex_style: 0, rect: [x, y + 12 + row * 12, (t.rect[2] - 28) / 2, 9] });
        }
        if count == 0 {
            t.items.push(Item { class: Class::Static, id: u32::MAX, text: "No tracks found".into(), style: VISIBLE, ex_style: 0, rect: [14, y + 12, t.rect[2] - 28, 9] });
        }
    }
    if template == crate::platform::gamepad::CONTROLLER {
        // OK and Cancel as wide and high as the Audio screen's, in the bottom corners: at the
        // game's size "Cancel" filled its button
        for (id, x) in [(CONTROLLER_OK, 2), (CONTROLLER_CANCEL, 345)] {
            if let Some(i) = t.items.iter_mut().find(|i| i.id == id) {
                i.rect = [x, 219, 49, 14];
            }
        }
        // Transform below Camera Key (y 210...223), as its row: between OK and Cancel, which
        // stay where they are
        let like = |t: &Template, id: u32| t.items.iter().find(|i| i.id == id).cloned();
        if let Some(mut label) = like(t, CAMERA_LABEL) {
            label.id = u32::MAX;
            label.text = "Transform".into();
            label.rect[1] += TRANSFORM_Y - 210;
            t.items.push(label);
        }
        for (camera, id) in CAMERA_BOXES.into_iter().zip(TRANSFORM_BOXES) {
            if let Some(mut b) = like(t, camera) {
                b.id = id;
                b.rect[1] = TRANSFORM_Y;
                t.items.push(b);
            }
        }
        // room for the words at the lettering's one width: the players' titles and the profile
        // buttons a little wider
        for i in &mut t.items {
            match i.id {
                1025 => i.rect[2] = 58,
                1154 => (i.rect[0], i.rect[2]) = (335, 58),
                1135 | 1136 => (i.rect[0], i.rect[2]) = (i.rect[0] - 5, 120),
                _ => {}
            }
        }
        // its bottom 237 met the dialog's (238): a little room below
        t.rect[3] += 3;
    }
    if template == crate::platform::gamepad::CONTROLLER && pad {
        // below the Transform row (y 224...237), auto check boxes, a row each; the dialog two
        // rows taller (and the 3 for the Transform row), OK and Cancel down with its bottom
        // (all moved down below by the rows on top)
        for ((v, a), x) in VIBRATION.into_iter().zip(ADVANCED_RUMBLE).zip([51, 235]) {
            t.items.push(Item { class: Class::Button, id: v, text: "Vibration".into(), style: VISIBLE | TABSTOP | 3, ex_style: 0, rect: [x, 239, 110, 10] });
            t.items.push(Item { class: Class::Button, id: a, text: "Advanced Rumble".into(), style: VISIBLE | TABSTOP | 3, ex_style: 0, rect: [x, 251, 110, 10] });
        }
        for i in t.items.iter_mut().filter(|i| CONTROLLER_OK_CANCEL.contains(&i.id)) {
            i.rect[1] += 26;
        }
        t.rect[3] += 26;
        // on top: each player's pad, the button pictures, the second set of bindings
        let y = 43;
        for i in &mut t.items {
            if !PLAYER_TITLES.contains(&i.id) {
                i.rect[1] += y;
            }
            if crate::platform::gamepad::secondary_editing() && [1135, 1136].contains(&i.id) {
                i.style &= !VISIBLE;
            }
        }
        t.rect[3] += y;
        let text = if crate::platform::gamepad::secondary_editing() { "Primary bindings..." } else { "Secondary bindings..." };
        t.items.push(Item { class: Class::Button, id: GAMEPAD_SECONDARY, text: text.into(), style: VISIBLE | TABSTOP, ex_style: 0, rect: [t.rect[2] / 2 - 60, 30, 120, 14] });
        t.items.push(Item { class: Class::Static, id: u32::MAX, text: "Save changes with OK before switching".into(), style: VISIBLE | 1, ex_style: 0, rect: [t.rect[2] / 2 - 95, 45, 190, 8] });
        let width = t.rect[2] * 24 / 100;
        for (index, id) in PLAYER_DEVICES.into_iter().enumerate() {
            let x = if index == 0 { t.rect[2] * 135 / 1000 } else { t.rect[2] * 625 / 1000 };
            t.items.push(Item { class: Class::ComboBox, id, text: String::new(), style: VISIBLE | TABSTOP | 3, ex_style: 0, rect: [x, 14, width, 80] });
        }
        let width = t.rect[2] * 22 / 100;
        t.items.push(Item { class: Class::ComboBox, id: GLYPH_STYLE, text: String::new(), style: VISIBLE | TABSTOP | 3, ex_style: 0, rect: [(t.rect[2] - width) / 2, 14, width, 65] });
    }
    if template == PROFILE {
        // the keyboard's profile for the keyboard's bindings, the pads' for the pad's
        let hidden = if pad { [KEYBOARD_PROFILE].as_slice() } else { PAD_PROFILES.as_slice() };
        for i in t.items.iter_mut().filter(|i| hidden.contains(&i.id)) {
            i.style &= !VISIBLE;
        }
    }
    if template == PROFILE && pad {
        // as far below Gravis as Gravis is below Sidewinder (30 units), same size and style
        let Some((style, r)) = t.items.iter().find(|i| i.id == GRAVIS).map(|i| (i.style, i.rect)) else { return };
        let item = Item { class: Class::Button, id: XBOX, text: "Xbox Controller".into(), style, ex_style: 0, rect: [r[0], r[1] + 30, r[2], r[3]] };
        t.items.push(item);
        let item = Item { class: Class::Button, id: PS1_PROFILE, text: "DualSense (PS1)".into(), style, ex_style: 0, rect: [r[0], r[1] + 60, r[2], r[3]] };
        t.items.push(item);
    }
    if template == JOIN {
        let Some(g) = t.items.iter().find(|i| i.id == JOIN_STATUS).map(|i| i.rect) else { return };
        let y = g[1] + g[3] + 4;
        t.items.push(Item { class: Class::Button, id: ADDRESS_GROUP, text: "Host Address (empty: local network)".into(), style: VISIBLE | 7, ex_style: 0, rect: [g[0], y, g[2], g[3]] });
        // like the game's edit boxes: a border, scrolling sideways
        t.items.push(Item { class: Class::Edit, id: ADDRESS, text: String::new(), style: VISIBLE | TABSTOP | 0x0080_0080, ex_style: 0, rect: [g[0] + 7, y + 12, g[2] - 14, 14] });
        let down = g[3] + 4;
        for i in t.items.iter_mut().filter(|i| i.id == JOIN_BUTTON || i.id == JOIN_CANCEL) {
            i.rect[1] += down;
        }
        t.rect[3] += down;
    }
    if template == PAUSE {
        // the game's four (a row of its own) and our three, one above the other below "Game
        // Paused": Resume, Video, Audio, Keyboard (the game's Controls), Mouse, Gamepad and, last,
        // Abort; the margins the game's own
        let Some(r) = t.items.iter().find(|i| i.id == PAUSE_BUTTONS[0]).map(|i| i.rect) else { return };
        let [left, top, _, height] = r;
        let place = |row: i32| menu_place([left, top], height, row);
        // (a static text, centred: the mission stands still behind the menu)
        t.items.push(Item { class: Class::Static, id: PAUSED_LABEL, text: "Game Paused".into(), style: VISIBLE | 1, ex_style: 0, rect: [left, top, PAUSE_WIDE, 8] });
        for (row, id) in [0, 6, 2, 3].into_iter().zip(PAUSE_BUTTONS) {
            if let Some(i) = t.items.iter_mut().find(|i| i.id == id) {
                i.rect = place(row);
            }
        }
        // default push buttons like the game's four (they are drawn so)
        for (row, id, text) in [(1, VIDEO, "Video"), (4, MENU_MOUSE, "Mouse"), (5, GAMEPAD, "Gamepad")] {
            t.items.push(Item { class: Class::Button, id, text: text.into(), style: VISIBLE | TABSTOP | 1, ex_style: 0, rect: place(row) });
        }
        t.rect[2] = 2 * left + PAUSE_WIDE;
        t.rect[3] = 2 * top + PAUSE_HEADING + 7 * height + 6 * PAUSE_GAP;
        // (Tab goes through the controls in their order here)
        t.items.sort_by_key(|i| i.rect[1]);
    }
    if template == PREFERENCES {
        // the game's Preferences is the Video screen, of the main menu's Preferences and of the
        // pause menu: the screen is named at its top, where there is room (`skinned.rs`)
        t.title = "Video".into();
        // Audio and the controls are screens of the menu; from the pause menu only what can
        // change while a mission runs
        let paused = super::is_open(PAUSE);
        let elsewhere = [CONTROLLER_BUTTON, AUDIO_BUTTON];
        let fixed = [DISPLAY_MODE, DISPLAY_MODE_LABEL, WINDOW_NOTE, GAME_FULLSCREEN];
        for i in t.items.iter_mut().filter(|i| elsewhere.contains(&i.id) || (paused && fixed.contains(&i.id))) {
            i.style &= !VISIBLE;
        }
        // the 3DFX Options group taller for our lighting boxes and the Advanced Graphics
        // button, OK and Cancel down
        if t.items.iter().any(|i| i.id == GAMMA) {
            for i in t.items.iter_mut() {
                if i.id == OPTIONS_GROUP {
                    i.rect[3] += LIGHT_ROWS + ADVANCED_ROWS;
                } else if i.id == OK || i.id == CANCEL {
                    i.rect[1] += LIGHT_ROWS + ADVANCED_ROWS;
                }
            }
            t.rect[3] += LIGHT_ROWS + ADVANCED_ROWS;
        }
        gamma_row(t);
        let place = |id: u32| t.items.iter().find(|i| i.id == id).map(|i| i.rect);
        let (Some(label), Some(combo)) = (place(PROCESSOR_LABEL), place(PROCESSOR_COMBO)) else { return };
        let filtering = place(FILTERING);
        let column = place(DISPLAY_MODE).map_or(115, |m| m[2]);
        let group = place(OPTIONS_GROUP);
        let gamma = place(GAMMA);
        let item = |class, id, text: &str, style, rect| Item { class, id, text: text.into(), style: VISIBLE | style, ex_style: 0, rect };
        // the left column, each list below its name: `video_column` puts them in their rows
        let at = |height| [combo[0], label[1], column, height];
        for (name, list, text) in [(RENDERER_LABEL, RENDERER, "Renderer"), (RESOLUTION_LABEL, RESOLUTION, "Resolution"), (FRAME_RATE_LABEL, FRAME_RATE, "Frame Rate"), (SHOW_FPS_LABEL, SHOW_FPS, "Show FPS"), (TEXTURES_LABEL, TEXTURES, "Textures"), (MSAA_LABEL, MSAA, "Anti-alias")] {
            t.items.push(item(Class::Static, name, text, 0, at(8)));
            t.items.push(item(Class::ComboBox, list, "", TABSTOP | 3, at(100)));
        }
        // and its boxes
        for (id, text) in [(FULLSCREEN, "Fullscreen"), (HIGHLIGHT, "Highlight Interactables"), (SKIP_INTRO, "Skip Intro Videos"), (VSYNC, "V-Sync")] {
            t.items.push(item(Class::Button, id, text, TABSTOP | 3, at(9)));
        }
        if let Some(f) = filtering {
            // an auto check box (BS_AUTOCHECKBOX) right of Filtering
            let rect = [f[0] + 58, f[1], 70, f[3]];
            t.items.push(item(Class::Button, WIDESCREEN, "Widescreen", TABSTOP | 3, rect));
        }
        if let Some(g) = gamma {
            // below the gamma slider and its Min/Max, in the group's new rows
            for (k, (id, text)) in [(COLORING, "Texture Coloring"), (PS_COLORS, "PlayStation Colors"), (PS_SHADING, "PlayStation Shading")].into_iter().enumerate() {
                let rect = [g[0], g[1] + g[3] + LIGHT_ROW - 1 + LIGHT_ROW * k as i32, 128, 9];
                t.items.push(item(Class::Button, id, text, TABSTOP | 3, rect));
            }
            // below them, as wide as the group
            if let Some(o) = group {
                let rect = [g[0], g[1] + g[3] + LIGHT_ROW - 1 + LIGHT_ROWS, o[0] + o[2] - 7 - g[0], 13];
                t.items.push(item(Class::Button, ADVANCED_BUTTON, "Advanced Graphics...", TABSTOP, rect));
            }
        }
        // what is the 3D renderer's alone (a size of its own, fullscreen) and a page cannot do
        // (also: V-Sync; the bar's Scale sizes the picture)
        let software = !three_d();
        if software || cfg!(target_arch = "wasm32") {
            t.items.retain(|i| ![RESOLUTION_LABEL, RESOLUTION, FULLSCREEN].contains(&i.id));
        }
        if cfg!(target_arch = "wasm32") {
            t.items.retain(|i| i.id != VSYNC);
        }
        // (hidden, not gone: the game reads its FullScreen box at Ok; its own resolutions are the
        // software renderer's, and keep their label)
        for i in &mut t.items {
            let pages = cfg!(target_arch = "wasm32") && [GAME_FULLSCREEN, WINDOW_NOTE].contains(&i.id);
            let ours = !software && [DISPLAY_MODE, DISPLAY_MODE_LABEL, GAME_FULLSCREEN, WINDOW_NOTE].contains(&i.id);
            if pages || ours {
                i.style &= !VISIBLE;
            }
            if !software && i.id == GAME_COLORING {
                i.style &= !VISIBLE;
            }
        }
        video_column(t, label[1], column, !software);
        if software {
            software_layout(t);
        }
        close_up(t);
    }
}

/// The game gives its gamma slider 64 of its group's 137 units, well under its name. Here it is
/// as wide as the group and right below the name, with "Min" and "Max" under its ends; the group
/// is that much shorter.
fn gamma_row(t: &mut Template) {
    let place = |id| t.items.iter().find(|i| i.id == id).map(|i| i.rect);
    let (Some(group), Some(label), Some(slider)) = (place(OPTIONS_GROUP), place(GAMMA_LABEL), place(GAMMA)) else { return };
    let (right, top) = (group[0] + group[2] - 7, label[1] + label[3]);
    let up = slider[1] + slider[3] - (top + 10);
    for i in &mut t.items {
        match i.id {
            GAMMA_LABEL => i.rect[2] = right - i.rect[0],
            GAMMA => i.rect = [slider[0], top, right - slider[0], 10],
            GAMMA_MIN => i.rect[1] = top + 11,
            GAMMA_MAX => {
                i.rect = [right - 25, top + 11, 25, 8];
                i.style |= 2; // (SS_RIGHT)
            }
            OPTIONS_GROUP => i.rect[3] -= up,
            _ => {}
        }
    }
}

/// Cancel on the left and OK on the right, in every dialog (the user's rule): where a screen has
/// them the other way round, they change places.
pub fn cancel_left(t: &mut Template) {
    let named = |name: &str| t.items.iter().position(|i| matches!(i.class, Class::Button) && i.text.replace('&', "").trim().eq_ignore_ascii_case(name));
    if let (Some(ok), Some(cancel)) = (named("OK"), named("Cancel")) {
        if t.items[cancel].rect[0] > t.items[ok].rect[0] {
            let (ok_at, cancel_at) = (t.items[ok].rect, t.items[cancel].rect);
            t.items[ok].rect = cancel_at;
            t.items[cancel].rect = ok_at;
            // (Tab goes through the controls in their order here: left to right)
            t.items.swap(ok, cancel);
        }
    }
}

/// Preferences under their title: no more space between than the title needs.
fn close_up(t: &mut Template) {
    const TOP: i32 = 22;
    let shown = t.items.iter().filter(|i| i.style & VISIBLE != 0).map(|i| i.rect[1]).min();
    if let Some(up) = shown.map(|y| y - TOP).filter(|&up| up > 0) {
        for i in &mut t.items {
            i.rect[1] -= up;
        }
        t.rect[3] -= up;
    }
}

/// The Video screen's left column: one below `top`, `width` wide, a label and its list a row
/// (the 3D renderer's only `with_3d`), then the boxes; OK and Cancel below it and the group on
/// the right.
fn video_column(t: &mut Template, top: i32, width: i32, with_3d: bool) {
    let mut y = top;
    let vsync = t.items.iter().any(|i| i.id == VSYNC);
    let rows = [(RENDERER_LABEL, RENDERER), (RESOLUTION_LABEL, RESOLUTION), (FRAME_RATE_LABEL, FRAME_RATE), (SHOW_FPS_LABEL, SHOW_FPS), (TEXTURES_LABEL, TEXTURES), (MSAA_LABEL, MSAA)];
    for (label, list) in rows {
        if !t.items.iter().any(|i| i.id == list) || (!with_3d && [RESOLUTION, TEXTURES, MSAA].contains(&list)) {
            continue;
        }
        // (V-Sync on the frame rate's label line)
        let beside = if vsync && list == FRAME_RATE { 44 } else { 0 };
        for i in &mut t.items {
            if i.id == label {
                i.rect = [i.rect[0], y, width - beside, 8];
            } else if i.id == list {
                i.rect = [i.rect[0], y + LIST_BELOW, width, i.rect[3]];
            } else if i.id == VSYNC && list == FRAME_RATE {
                i.rect = [7 + width - 40, y - 1, 40, 9];
            }
        }
        y += PAUSED_ROW;
    }
    let (mut bottom, mut down) = (y, 2);
    for id in [FULLSCREEN, HIGHLIGHT, SKIP_INTRO] {
        if !with_3d && id == FULLSCREEN {
            continue;
        }
        if let Some(i) = t.items.iter_mut().find(|i| i.id == id) {
            i.rect = [i.rect[0], y + down, width, i.rect[3]];
            bottom = i.rect[1] + i.rect[3];
            down += 12;
        }
    }
    // (the game shows the group with the 3D renderer only)
    let group = t.items.iter().find(|i| with_3d && i.id == OPTIONS_GROUP && i.style & VISIBLE != 0);
    bottom = bottom.max(group.map_or(0, |g| g.rect[1] + g.rect[3]));
    // OK and Cancel right below, the dialog no taller than that
    for i in t.items.iter_mut().filter(|i| i.id == OK || i.id == CANCEL) {
        i.rect[1] = bottom + 8;
        t.rect[3] = i.rect[1] + i.rect[3] + 7;
    }
}

/// Preferences with the software renderer: the game's own display controls, which it keeps at
/// the top (under our title), in the right column where the 3D renderer has its options.
fn software_layout(t: &mut Template) {
    let Some(group) = t.items.iter().find(|i| i.id == OPTIONS_GROUP).map(|i| i.rect) else { return };
    let (x, mut y) = (group[0] + 6, group[1] + 2);
    for (id, width, height, down, below) in [
        (DISPLAY_MODE_LABEL, 125, Some(8), 0, LIST_BELOW),
        (DISPLAY_MODE, 125, None, 0, 16),
        (GAME_COLORING, 113, Some(9), 0, 12),
        (GAME_FULLSCREEN, 113, Some(9), 0, 12),
        (WINDOW_NOTE, 131, Some(8), 0, 10),
    ] {
        if let Some(i) = t.items.iter_mut().find(|i| i.id == id && i.style & VISIBLE != 0) {
            i.rect = [x, y + down, width, height.unwrap_or(i.rect[3])];
            y += below;
        }
    }
}

pub fn init(d: &mut Dialog) {
    if d.template == crate::platform::gamepad::CONTROLLER {
        crate::platform::transform::dialog_open();
        if !crate::platform::gamepad::editing() {
            crate::platform::mouse::edit_start();
        }
    }
    if d.template == AUDIO {
        for (i, (_, on)) in crate::platform::menumusic::choices().into_iter().take(MENU_MUSIC_LIMIT).enumerate() {
            if let Some(c) = d.control(MENU_MUSIC_FIRST + i as u32) {
                c.check = on as u32;
            }
        }
    }
    // the Controller dialog binds the keyboard now, Gamepad the pad; and the game's "Abort Game"
    // leaves the mission for the main menu, not the game (the game writes both at WM_INITDIALOG)
    if d.template == PAUSE {
        for (id, text) in [(PAUSE_BUTTONS[3], "Keyboard"), (PAUSE_BUTTONS[1], "Quit Mission")] {
            if let Some(c) = d.control(id) {
                c.text = text.into();
            }
        }
    }
    // the game names the columns at WM_INITDIALOG
    if d.template == crate::platform::gamepad::CONTROLLER && crate::platform::gamepad::editing() {
        let titles = if crate::platform::gamepad::secondary_editing() {
            ["Pad 1 Alt", "Pad 2 Alt"]
        } else {
            ["Gamepad 1", "Gamepad 2"]
        };
        for (id, text) in PLAYER_TITLES.into_iter().zip(titles) {
            if let Some(c) = d.control(id) {
                c.text = text.into();
            }
        }
        for (p, id) in VIBRATION.into_iter().enumerate() {
            if let Some(c) = d.control(id) {
                c.check = crate::platform::rumble::enabled(p) as u32;
            }
        }
        for (p, id) in ADVANCED_RUMBLE.into_iter().enumerate() {
            if let Some(c) = d.control(id) {
                c.check = crate::platform::rumble::advanced(p) as u32;
            }
        }
        if let Some(c) = d.control(GLYPH_STYLE) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = vec![("Glyphs: Auto".into(), 0), ("Glyphs: Xbox".into(), 1), ("Glyphs: PS".into(), 2)];
                *sel = super::controller_glyphs::style() as i32;
            }
        }
        let (choices, selected) = crate::platform::dinput::controller_choices();
        for (player, id) in PLAYER_DEVICES.into_iter().enumerate() {
            if let Some(c) = d.control(id) {
                if let Kind::Combo { items, sel, .. } = &mut c.kind {
                    items.push(("Automatic".into(), 0));
                    items.push(("Disabled".into(), u32::MAX));
                    items.extend(choices.iter().cloned());
                    if let Some(device) = selected[player] {
                        let value = u32::try_from(device).ok().and_then(|id| id.checked_add(1));
                        if let Some(value) = value {
                            if !items.iter().any(|item| item.1 == value) {
                                items.push(("Disconnected".into(), value));
                            }
                            *sel = items.iter().position(|item| item.1 == value).unwrap_or(0) as i32;
                        }
                    } else {
                        *sel = 0;
                    }
                    c.text = items[*sel as usize].0.clone();
                }
            }
        }
    }
    if d.template == ADVANCED {
        if let Some(c) = d.control(AMBIENT_OCCLUSION) {
            c.check = crate::platform::ao::enabled() as u32;
        }
        if let Some(c) = d.control(DYNAMIC_LIGHTS) {
            c.check = crate::platform::lights::enabled() as u32;
        }
        if let Some(c) = d.control(SHADOWS) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::shadows::MODES.iter().map(|&(k, name)| (name.into(), k as u32)).collect();
                *sel = crate::platform::shadows::mode() as i32;
            }
        }
        if let Some(c) = d.control(SHADOW_QUALITY) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::shadows::QUALITIES.iter().map(|&(k, name)| (name.into(), k as u32)).collect();
                *sel = crate::platform::shadows::quality() as i32;
            }
        }
        if let Some(c) = d.control(LIT_SMOKE) {
            c.check = crate::platform::lights::smoke_chosen() as u32;
        }
        if let Some(c) = d.control(HEAT) {
            c.check = crate::platform::heat::enabled() as u32;
        }
        if let Some(c) = d.control(BLOOM) {
            c.check = crate::platform::bloom::enabled() as u32;
        }
        if let Some(c) = d.control(DEPTH_BUFFER) {
            c.check = crate::platform::zbuffer::enabled() as u32;
        }
        if let Some(c) = d.control(SMOOTH_ANIMATIONS) {
            c.check = crate::platform::anim::enabled() as u32;
        }
        if let Some(c) = d.control(PERSPECTIVE) {
            c.check = crate::platform::glide::perspective() as u32;
        }
        if let Some(c) = d.control(TONEMAP) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::tonemap::CHOICES.iter().map(|&(k, name)| (name.into(), k as u32)).collect();
                *sel = crate::platform::tonemap::curve() as i32;
            }
        }
    }
    if d.template == MOUSE_SCREEN {
        let used = crate::platform::mouse::used();
        if let Some(c) = d.control(USE_MOUSE) {
            c.check = used as u32;
        }
        let turn = crate::platform::mouse::percent();
        if let Some(c) = d.control(MOUSE_TURN) {
            c.enabled = used;
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::mouse::CHOICES.iter().map(|&p| (if p == 0 { "Off".into() } else { format!("{p}%") }, p)).collect();
                // (the page's bar has steps of its own)
                if !items.iter().any(|i| i.1 == turn) {
                    items.push((format!("{turn}%"), turn));
                }
                *sel = items.iter().position(|i| i.1 == turn).unwrap_or(0) as i32;
            }
        }
    }
    if d.template == JOIN {
        if let Some(c) = d.control(ADDRESS) {
            c.text = saved_address();
        }
    }
    if d.template == PREFERENCES {
        // the game's "3DFX Options" (named at WM_INITDIALOG): it holds the picture's settings
        if let Some(c) = d.control(OPTIONS_GROUP) {
            c.text = "Video Preferences".into();
        }
        for id in [PROCESSOR_LABEL, PROCESSOR_COMBO] {
            if let Some(c) = d.control(id) {
                c.visible = false;
            }
        }
        let current = renderer();
        if let Some(c) = d.control(RENDERER) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = RENDERERS.iter().enumerate().map(|(k, &(_, name))| (name.to_string(), k as u32)).collect();
                *sel = RENDERERS.iter().position(|(value, _)| value.eq_ignore_ascii_case(&current)).map_or(0, |k| k as i32);
            }
        }
        // only the Glide renderer draws wide; the box sits in its options group
        let glide = d.control(FILTERING).is_some_and(|c| c.visible);
        if let Some(c) = d.control(WIDESCREEN) {
            c.check = crate::platform::wide::enabled() as u32;
            c.visible = glide;
        }
        for (id, on) in [(COLORING, crate::platform::light::coloring()), (PS_COLORS, crate::platform::light::ps_colors()), (PS_SHADING, crate::platform::light::ps_shading())] {
            if let Some(c) = d.control(id) {
                c.check = on as u32;
                c.visible = glide;
            }
        }
        if let Some(c) = d.control(ADVANCED_BUTTON) {
            c.visible = glide;
        }
        // with Glide the game's resolution does not matter (we draw at ours): its list makes way
        if let Some(c) = d.control(DISPLAY_MODE) {
            c.visible &= !glide;
        }
        let full = crate::platform::window::is_fullscreen();
        if let Some(c) = d.control(FULLSCREEN) {
            c.check = full as u32;
            c.visible = glide;
        }
        if let Some(c) = d.control(VSYNC) {
            c.check = crate::platform::fps::vsync() as u32;
        }
        if let Some(c) = d.control(SHOW_FPS) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::stats::CHOICES.iter().enumerate().map(|(k, &name)| (name.into(), k as u32)).collect();
                *sel = crate::platform::stats::place() as i32;
            }
        }
        if let Some(c) = d.control(SKIP_INTRO) {
            c.check = crate::platform::dshow::skip_intro() as u32;
        }
        if let Some(c) = d.control(HIGHLIGHT) {
            c.check = crate::platform::highlight::enabled() as u32;
        }
        let fps = crate::platform::fps::chosen();
        if let Some(c) = d.control(FRAME_RATE) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::fps::CHOICES
                    .iter()
                    .map(|&f| {
                        let name = match f {
                            0 => "Original (37.5)".into(),
                            crate::platform::fps::UNLIMITED => "Unlimited".into(),
                            _ => format!("{f} fps"),
                        };
                        (name, f)
                    })
                    .collect();
                *sel = items.iter().position(|i| i.1 == fps).unwrap_or(0) as i32;
            }
        }
        // texture filtering: only Glide filters
        let filter = crate::platform::glide::filtering();
        for id in [TEXTURES_LABEL, TEXTURES] {
            if let Some(c) = d.control(id) {
                c.visible = glide;
            }
        }
        if let Some(c) = d.control(TEXTURES) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::glide::FILTER_CHOICES
                    .iter()
                    .map(|&f| {
                        let name = match f {
                            0 => "Original".into(),
                            1 => "Trilinear".into(),
                            _ => format!("Anisotropic {f}x"),
                        };
                        (name, f)
                    })
                    .collect();
                *sel = items.iter().position(|i| i.1 == filter).unwrap_or(0) as i32;
            }
        }
        // anti-aliasing: Glide only, too
        let samples = crate::platform::glide::msaa();
        for id in [MSAA_LABEL, MSAA] {
            if let Some(c) = d.control(id) {
                c.visible = glide;
            }
        }
        if let Some(c) = d.control(MSAA) {
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                *items = crate::platform::glide::MSAA_CHOICES
                    .iter()
                    .map(|&n| (if n == 0 { "Off".into() } else { format!("MSAA {n}x") }, n))
                    .collect();
                *sel = items.iter().position(|i| i.1 == samples).unwrap_or(0) as i32;
            }
        }
        let (desktop, modes) = crate::platform::window::display_modes();
        let current = crate::platform::display::chosen().map_or(0, |(w, h)| w << 16 | h);
        if let Some(c) = d.control(RESOLUTION) {
            c.visible = glide;
            if let Kind::Combo { items, sel, .. } = &mut c.kind {
                items.push((format!("Desktop ({}x{})", desktop.0, desktop.1), 0));
                items.extend(modes.iter().map(|&(w, h)| (format!("{w}x{h}"), w << 16 | h)));
                if current != 0 && !items.iter().any(|i| i.1 == current) {
                    items.push((format!("{}x{}", current >> 16, current & 0xffff), current));
                }
                *sel = items.iter().position(|i| i.1 == current).unwrap_or(0) as i32;
            }
        }
    }
}

/// A click on one of our controls; returns what the modal loop is to do then.
pub fn command(d: &mut Dialog, id: u32) -> Option<After> {
    use crate::platform::dinput;
    match id {
        VIDEO => Some(After::Open(PREFERENCES, PREFERENCES_PROC.at())),
        MENU_AUDIO => Some(After::Open(AUDIO, AUDIO_PROC.at())),
        MENU_KEYBOARD => Some(After::Open(crate::platform::gamepad::CONTROLLER, crate::platform::gamepad::CONTROLLER_PROC.at())),
        MENU_MOUSE => Some(After::Ours(MOUSE_SCREEN)),
        // the turning is the mouse's: greyed with the mouse off
        USE_MOUSE => {
            let on = d.control(id).is_some_and(|c| c.check != 0);
            if let Some(c) = d.control(MOUSE_TURN) {
                c.enabled = on;
            }
            None
        }
        ADVANCED_BUTTON => Some(After::Ours(ADVANCED)),
        GAMEPAD => {
            crate::platform::gamepad::select_secondary(false);
            Some(After::Gamepad)
        }
        GAMEPAD_SECONDARY if d.template == crate::platform::gamepad::CONTROLLER && crate::platform::gamepad::editing() => {
            d.result = Some(GAMEPAD_SECONDARY);
            None
        }
        // a Transform box: the one the game's key hook and pad capture write into, as the
        // game's boxes do on a click (0x4030f7: the old one shown plain, this one inverted)
        id if TRANSFORM_BOXES.contains(&id) && d.template == crate::platform::gamepad::CONTROLLER => {
            let field = crate::platform::user32::CONTROLLER_FIELD.at();
            if let Some(c) = d.control(mem().rd32(field)) {
                c.inverted = false;
            }
            if let Some(c) = d.control(id) {
                c.inverted = true;
            }
            mem().wr32(field, id);
            None
        }
        XBOX => {
            // as the game's profile buttons: show its bindings, remember the choice
            mem().wr32(dinput::PROFILE_CHOICE.at(), dinput::XBOX_CHOICE);
            Some(After::Call(dinput::PROFILE_SHOW.at(), vec![d.hwnd, dinput::xbox_profile(), 14]))
        }
        // switched on: the small motor for a moment, as the PS1's options menu does
        id if VIBRATION.contains(&id) => {
            let p = (id == VIBRATION[1]) as usize;
            if d.control(id).is_some_and(|c| c.check != 0) {
                crate::platform::rumble::feedback(p);
            }
            None
        }
        PS1_PROFILE => {
            mem().wr32(dinput::PROFILE_CHOICE.at(), dinput::PS1_CHOICE);
            Some(After::Call(dinput::PROFILE_SHOW.at(), vec![d.hwnd, dinput::ps1_profile(), 14]))
        }
        _ => None,
    }
}

fn saved_address() -> String {
    advapi32::value("", "JoinAddress").map(|(_, d)| d.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect()).unwrap_or_default()
}

/// The host address typed into the Join dialog (`dplay.rs` looks for sessions there; empty:
/// on the local network), kept for the next time.
pub fn join_address() -> String {
    let Some(a) = super::text_in(JOIN, ADDRESS) else { return saved_address() };
    if a != saved_address() {
        let mut v = a.clone().into_bytes();
        v.push(0);
        advapi32::set_value("", "JoinAddress", 1, &v);
    }
    a
}

pub fn ok(d: &mut Dialog) {
    if d.template == crate::platform::gamepad::CONTROLLER && !crate::platform::gamepad::editing() {
        crate::platform::mouse::edit_save();
    }
    if d.template == crate::platform::gamepad::CONTROLLER {
        let text = |id| d.control(id).map(|c| c.text.clone());
        if let [Some(a), Some(b)] = TRANSFORM_BOXES.map(text) {
            crate::platform::transform::dialog_ok([a, b]);
        }
    }
    for (p, id) in VIBRATION.into_iter().enumerate() {
        if let Some(on) = d.control(id).map(|c| c.check != 0) {
            crate::platform::rumble::set_enabled(p, on);
        }
    }
    for (p, id) in ADVANCED_RUMBLE.into_iter().enumerate() {
        if let Some(on) = d.control(id).map(|c| c.check != 0) {
            crate::platform::rumble::set_advanced(p, on);
        }
    }
    if d.template == AUDIO {
        let choices = crate::platform::menumusic::choices();
        let enabled: Vec<_> = choices.iter().enumerate().map(|(i, (_, on))| {
            if i < MENU_MUSIC_LIMIT {
                d.control(MENU_MUSIC_FIRST + i as u32).map_or(*on, |c| c.check != 0)
            } else {
                *on
            }
        }).collect();
        crate::platform::menumusic::set_choices(&enabled);
    }
    if d.template == crate::platform::gamepad::CONTROLLER && crate::platform::gamepad::editing() {
        let mut devices = [None; 2];
        for (player, id) in PLAYER_DEVICES.into_iter().enumerate() {
            devices[player] = d.control(id).and_then(|c| match &c.kind {
                Kind::Combo { items, sel, .. } => items.get(*sel as usize).and_then(|item| item.1.checked_sub(1)).map(|id| id as usize),
                _ => None,
            });
        }
        crate::platform::dinput::set_player_devices(devices);
        if let Some(value) = d.control(GLYPH_STYLE).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|item| item.1),
            _ => None,
        }) {
            super::controller_glyphs::set_style(value);
        }
    }
    if d.template == PREFERENCES {
        let chosen = d.control(RENDERER).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).and_then(|i| RENDERERS.get(i.1 as usize)),
            _ => None,
        });
        if let Some(&(value, _)) = chosen {
            let mut v = value.as_bytes().to_vec();
            v.push(0);
            advapi32::set_value("", "Group", 1, &v);
            CHOSEN_RENDERER.store(!value.eq_ignore_ascii_case("Software") as i32, Ordering::Relaxed);
        }
        let size = d.control(RESOLUTION).filter(|c| c.visible).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(on) = d.control(FULLSCREEN).filter(|c| c.visible).map(|c| c.check != 0) {
            crate::platform::display::set_fullscreen(on);
        }
        if let Some(v) = size {
            crate::platform::display::set_chosen((v != 0).then_some((v >> 16, v & 0xffff)));
        }
        let fps = d.control(FRAME_RATE).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(f) = fps {
            use crate::platform::fps;
            // (in a browser "Ok" leaves an unchosen rate following the screen)
            if !(cfg!(target_arch = "wasm32") && fps::keeps_display(fps::stored(), fps::chosen(), f)) {
                fps::set_chosen(f);
            }
        }
        let corner = d.control(SHOW_FPS).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(corner) = corner {
            crate::platform::stats::set_place(corner);
        }
        if let Some(on) = d.control(SKIP_INTRO).map(|c| c.check != 0) {
            crate::platform::dshow::set_skip_intro(on);
        }
        if let Some(on) = d.control(HIGHLIGHT).map(|c| c.check != 0) {
            crate::platform::highlight::set_enabled(on);
        }
        if let Some(on) = d.control(VSYNC).map(|c| c.check != 0) {
            crate::platform::fps::set_vsync(on);
        }
        let filter = d.control(TEXTURES).filter(|c| c.visible).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(f) = filter {
            crate::platform::glide::set_filtering(f);
        }
        let samples = d.control(MSAA).filter(|c| c.visible).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(n) = samples {
            crate::platform::glide::set_msaa(n);
        }
        if let Some(on) = d.control(WIDESCREEN).map(|c| c.check != 0) {
            crate::platform::wide::set_enabled(on);
        }
        if let Some(on) = d.control(COLORING).filter(|c| c.visible).map(|c| c.check != 0) {
            crate::platform::light::set_coloring(on);
        }
        if let Some(on) = d.control(PS_COLORS).filter(|c| c.visible).map(|c| c.check != 0) {
            crate::platform::light::set_ps_colors(on);
        }
        if let Some(on) = d.control(PS_SHADING).filter(|c| c.visible).map(|c| c.check != 0) {
            crate::platform::light::set_ps_shading(on);
        }
        // the game's gamma takes effect at once (the game sets it only when Glide starts)
        let gamma = d.control(GAMMA).filter(|c| c.visible).and_then(|c| match c.kind {
            Kind::Track { pos, .. } => Some(pos),
            _ => None,
        });
        if let Some(on) = d.control(FILTERING).filter(|c| c.visible).map(|c| c.check != 0) {
            advapi32::set_value("", "Filtering", 4, &(on as u32).to_le_bytes());
        }
        if let Some(pos) = gamma {
            advapi32::set_value("", "Gamma", 4, &(pos as u32).to_le_bytes());
            let at = |a: u32| f64::from_bits(mem().rd32(a) as u64 | (mem().rd32(a + 4) as u64) << 32);
            crate::platform::glide::set_gamma((pos as f64 * at(GAMMA_SCALE.at()) - at(GAMMA_BASE.at())) as f32);
        }
    }
    if d.template == MOUSE_SCREEN {
        if let Some(on) = d.control(USE_MOUSE).map(|c| c.check != 0) {
            crate::platform::mouse::set_used(on);
        }
        if let Some(turn) = d.control(MOUSE_TURN).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        }) {
            crate::platform::mouse::set_percent(turn);
        }
    }
    if d.template == ADVANCED {
        if let Some(on) = d.control(AMBIENT_OCCLUSION).map(|c| c.check != 0) {
            crate::platform::ao::set_enabled(on);
        }
        if let Some(on) = d.control(DYNAMIC_LIGHTS).map(|c| c.check != 0) {
            crate::platform::lights::set_enabled(on);
        }
        let chosen = |id| {
            d.controls.iter().find(|c| c.id == id).and_then(|c| match &c.kind {
                Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
                _ => None,
            })
        };
        if let Some(&(m, _)) = chosen(SHADOWS).and_then(|v| crate::platform::shadows::MODES.get(v as usize)) {
            crate::platform::shadows::set_mode(m);
        }
        if let Some(&(q, _)) = chosen(SHADOW_QUALITY).and_then(|v| crate::platform::shadows::QUALITIES.get(v as usize)) {
            crate::platform::shadows::set_quality(q);
        }
        if let Some(on) = d.control(LIT_SMOKE).map(|c| c.check != 0) {
            crate::platform::lights::set_smoke(on);
        }
        if let Some(on) = d.control(HEAT).map(|c| c.check != 0) {
            crate::platform::heat::set_enabled(on);
        }
        if let Some(on) = d.control(BLOOM).map(|c| c.check != 0) {
            crate::platform::bloom::set_enabled(on);
        }
        if let Some(on) = d.control(DEPTH_BUFFER).map(|c| c.check != 0) {
            crate::platform::zbuffer::set_enabled(on);
        }
        if let Some(on) = d.control(SMOOTH_ANIMATIONS).map(|c| c.check != 0) {
            crate::platform::anim::set_enabled(on);
        }
        if let Some(on) = d.control(PERSPECTIVE).map(|c| c.check != 0) {
            crate::platform::glide::set_perspective(on);
        }
        let curve = d.control(TONEMAP).and_then(|c| match &c.kind {
            Kind::Combo { items, sel, .. } => items.get(*sel as usize).map(|i| i.1),
            _ => None,
        });
        if let Some(v) = curve {
            crate::platform::tonemap::set_curve(crate::platform::tonemap::Curve::from_value(v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controller_screens_ok_and_cancel_have_room_for_their_words() {
        let button = |id, text: &str, rect| Item { class: Class::Button, id, text: text.into(), style: VISIBLE, ex_style: 0, rect };
        // as the game's Controller screen (the Keyboard and the Gamepad one) has them
        let items = vec![button(1027, "OK", [2, 217, 43, 19]), button(1028, "Cancel", [351, 218, 42, 18])];
        let mut t = Template { style: 0, title: String::new(), rect: [0, 0, 394, 238], font: None, items };
        adjust(crate::platform::gamepad::CONTROLLER, &mut t);
        let rect = |id| t.items.iter().find(|i| i.id == id).unwrap().rect;
        // as wide as the Audio screen's (50) and as high, in the corners
        assert_eq!(rect(1027), [2, 219, 49, 14]);
        assert_eq!(rect(1028), [345, 219, 49, 14]);
    }

    #[test]
    fn the_pause_menu_has_abort_game_last() {
        // the game's four buttons: Resume, Abort, Audio, Controls
        let button = |id| Item { class: Class::Button, id, text: String::new(), style: VISIBLE, ex_style: 0, rect: [7, 7, 50, 14] };
        let mut t = Template { style: 0, title: String::new(), rect: [0, 0, 300, 30], font: None, items: PAUSE_BUTTONS.map(button).into() };
        adjust(PAUSE, &mut t);
        let buttons: Vec<_> = t.items.iter().filter(|i| matches!(i.class, Class::Button)).collect();
        // Resume, Video, Audio, Keyboard, Mouse, Gamepad, Abort: from the top, and as Tab goes
        assert_eq!(buttons.iter().map(|i| i.id).collect::<Vec<_>>(), [1138, VIDEO, 1139, 1140, MENU_MOUSE, GAMEPAD, 1137]);
        assert!(buttons.windows(2).all(|w| w[0].rect[1] < w[1].rect[1]));
        assert!(buttons.iter().all(|i| i.rect[1] + i.rect[3] < t.rect[3]), "all inside");
    }

    #[test]
    fn the_preferences_menu_is_made_as_the_pause_menu() {
        let t = template(MENU);
        let buttons: Vec<_> = t.items.iter().filter(|i| matches!(i.class, Class::Button)).collect();
        assert_eq!(buttons.iter().map(|i| (i.id, i.text.as_str())).collect::<Vec<_>>(), [(VIDEO, "Video"), (MENU_AUDIO, "Audio"), (MENU_KEYBOARD, "Keyboard"), (MENU_MOUSE, "Mouse"), (GAMEPAD, "Gamepad"), (2, "Back")]);
        // as wide, as high and as far apart as the pause menu's, below a heading like its
        assert_eq!(buttons.iter().map(|i| i.rect).collect::<Vec<_>>(), std::array::from_fn::<_, 6, _>(|row| [7, 21 + row as i32 * 18, 96, 14]));
        assert!(t.items.iter().any(|i| i.id == PAUSED_LABEL && i.text == "Preferences" && i.rect == [7, 7, 96, 8]));
        assert_eq!((t.rect[2], t.rect[3]), (110, 132));
    }

    #[test]
    fn the_mouse_screen_has_use_mouse_and_mouse_turning() {
        let mut t = template(MOUSE_SCREEN);
        cancel_left(&mut t);
        let rect = |id| t.items.iter().find(|i| i.id == id).unwrap().rect;
        assert!(rect(USE_MOUSE)[1] < rect(MOUSE_TURN_LABEL)[1]);
        assert_eq!(rect(MOUSE_TURN)[1], rect(MOUSE_TURN_LABEL)[1] + LIST_BELOW);
        // Cancel left, OK right, on one row below the list's box
        let (ok, cancel) = (rect(1), rect(2));
        // (the list's box is 8 high: the buttons 8 below it, as below the Video screen's column)
        assert!(cancel[0] < ok[0] && cancel[1] == ok[1] && ok[1] == rect(MOUSE_TURN)[1] + 16, "{ok:?}");
        assert!(ok[1] + ok[3] < t.rect[3] && ok[0] + ok[2] < t.rect[2]);
    }

    #[test]
    fn the_software_renderers_controls_are_beside_the_renderer_choice_not_under_the_title() {
        // as Preferences has them where they matter here: the game's at its top, ours below
        let item = |id, rect| Item { class: Class::Button, id, text: String::new(), style: VISIBLE, ex_style: 0, rect };
        let items = vec![
            item(DISPLAY_MODE_LABEL, [7, 7, 69, 8]),
            item(DISPLAY_MODE, [7, 17, 115, 148]),
            item(GAME_FULLSCREEN, [156, 19, 113, 9]),
            item(GAME_COLORING, [156, 34, 113, 9]),
            item(WINDOW_NOTE, [7, 33, 143, 8]),
            item(OPTIONS_GROUP, [132, 47, 137, 122]),
        ];
        let mut t = Template { style: 0, title: "Preferences".into(), rect: [0, 0, 277, 230], font: None, items };
        software_layout(&mut t);
        let rect = |id| t.items.iter().find(|i| i.id == id).map(|i| i.rect);
        // nothing in the title's rows, all in the right column
        for id in [DISPLAY_MODE_LABEL, DISPLAY_MODE, GAME_FULLSCREEN, GAME_COLORING, WINDOW_NOTE] {
            let r = rect(id).unwrap();
            assert!(r[1] >= 47 && r[0] >= 132, "control {id} at {r:?}");
        }
        // the list under its name
        assert_eq!(rect(DISPLAY_MODE_LABEL).unwrap()[1] + 8, rect(DISPLAY_MODE).unwrap()[1]);
    }

    #[test]
    fn cancel_is_on_the_left_and_ok_on_the_right() {
        // as the game has them, OK first
        let button = |id, text: &str, rect| Item { class: Class::Button, id, text: text.into(), style: VISIBLE, ex_style: 0, rect };
        let items = vec![button(1001, "OK", [7, 139, 50, 14]), button(1002, "Cancel", [219, 139, 50, 14])];
        let mut t = Template { style: 0, title: String::new(), rect: [0, 0, 277, 158], font: None, items };
        cancel_left(&mut t);
        let rect = |t: &Template, id| t.items.iter().find(|i| i.id == id).unwrap().rect;
        assert_eq!((rect(&t, 1002), rect(&t, 1001)), ([7, 139, 50, 14], [219, 139, 50, 14]));
        // and they stay so
        cancel_left(&mut t);
        assert_eq!(rect(&t, 1002), [7, 139, 50, 14]);
    }

    #[test]
    fn the_gamma_slider_fills_its_group_right_under_its_name() {
        let item = |id, rect| Item { class: Class::Button, id, text: String::new(), style: VISIBLE, ex_style: 0, rect };
        // as the game's Preferences has them
        let items = vec![item(OPTIONS_GROUP, [132, 47, 137, 70]), item(GAMMA_LABEL, [138, 75, 74, 8]), item(GAMMA, [138, 87, 64, 15]), item(GAMMA_MIN, [138, 103, 29, 8]), item(GAMMA_MAX, [189, 103, 22, 8])];
        let mut t = Template { style: 0, title: String::new(), rect: [0, 0, 277, 158], font: None, items };
        gamma_row(&mut t);
        let at = |id| t.items.iter().find(|i| i.id == id).unwrap();
        // the name as wide as the slider, for its letters at the menu's size
        assert_eq!(at(GAMMA_LABEL).rect, [138, 75, 124, 8]);
        // from its name's left edge to the group's inner right one, right below the name
        assert_eq!(at(GAMMA).rect, [138, 83, 124, 10]);
        // "Min" and "Max" under its ends
        assert_eq!(at(GAMMA_MIN).rect, [138, 94, 29, 8]);
        assert_eq!(at(GAMMA_MAX).rect, [237, 94, 25, 8]);
        assert_eq!(at(GAMMA_MAX).style & 3, 2, "to the right");
        // the group no taller than what is left in it needs
        assert_eq!(at(OPTIONS_GROUP).rect[3], 61);
    }

    #[test]
    fn preferences_start_right_below_their_title() {
        let item = |id, style, rect| Item { class: Class::Button, id, text: String::new(), style, ex_style: 0, rect };
        // the first thing shown is far down, something hidden above it
        let items = vec![item(1, 0, [7, 7, 50, 9]), item(2, VISIBLE, [132, 47, 137, 70]), item(3, VISIBLE, [7, 139, 50, 14])];
        let mut t = Template { style: 0, title: "Preferences".into(), rect: [0, 0, 277, 158], font: None, items };
        close_up(&mut t);
        assert_eq!((t.items[1].rect[1], t.items[2].rect[1], t.rect[3]), (22, 114, 133));
    }

    #[test]
    fn the_video_screens_left_column_is_even() {
        let item = |id| Item { class: Class::ComboBox, id, text: String::new(), style: VISIBLE, ex_style: 0, rect: [7, 0, 111, 100] };
        let rows = [(RENDERER_LABEL, RENDERER), (RESOLUTION_LABEL, RESOLUTION), (FRAME_RATE_LABEL, FRAME_RATE), (SHOW_FPS_LABEL, SHOW_FPS), (TEXTURES_LABEL, TEXTURES), (MSAA_LABEL, MSAA)];
        let boxes = [FULLSCREEN, HIGHLIGHT, SKIP_INTRO];
        let button = |id, rect| Item { class: Class::Button, id, text: String::new(), style: VISIBLE, ex_style: 0, rect };
        let items = rows.iter().flat_map(|&(label, combo)| [item(label), item(combo)]).chain(boxes.map(item)).chain([button(OPTIONS_GROUP, [132, 47, 137, 122]), button(OK, [7, 139, 50, 14]), button(CANCEL, [219, 139, 50, 14])]).collect();
        let mut t = Template { style: 0, title: "Video".into(), rect: [0, 0, 277, 230], font: None, items };
        video_column(&mut t, 49, 115, true);
        let rect = |t: &Template, id| t.items.iter().find(|i| i.id == id).unwrap().rect;
        for (k, (label, combo)) in rows.into_iter().enumerate() {
            let y = 49 + PAUSED_ROW * k as i32;
            // the list right below its label, the space between the rows
            assert_eq!([rect(&t, label), rect(&t, combo)], [[7, y, 115, 8], [7, y + 8, 115, 100]], "row {k}");
        }
        // the boxes follow, one pitch of their own
        let below = 49 + PAUSED_ROW * 6;
        assert_eq!(boxes.map(|id| rect(&t, id)[1]), [below + 2, below + 14, below + 26]);
        // OK and Cancel below them, the dialog ending there
        let ok = rect(&t, OK);
        assert!(ok[1] >= rect(&t, SKIP_INTRO)[1] + rect(&t, SKIP_INTRO)[3]);
        assert_eq!(t.rect[3], ok[1] + ok[3] + 7);
        // the software renderer's: without the 3D renderer's rows, no holes
        video_column(&mut t, 49, 115, false);
        assert_eq!([rect(&t, FRAME_RATE_LABEL)[1], rect(&t, SHOW_FPS_LABEL)[1]], [49 + PAUSED_ROW, 49 + PAUSED_ROW * 2]);
        // a column shorter than the group on the right: OK below the group, which the software
        // renderer does not show and makes no room for
        t.items.retain(|i| !boxes.contains(&i.id) && ![RESOLUTION, TEXTURES, MSAA].contains(&i.id));
        video_column(&mut t, 49, 115, true);
        assert_eq!(rect(&t, OK)[1], 47 + 122 + 8, "below the group");
        video_column(&mut t, 49, 115, false);
        assert_eq!(rect(&t, OK)[1], 49 + PAUSED_ROW * 3 + 8, "right below the column");
    }

    #[test]
    fn each_key_box_is_one_players_action() {
        assert_eq!(key_box(0x406), Some(0)); // player 1's forward
        assert_eq!(key_box(0x409), Some(4)); // and gun
        assert_eq!(key_box(0x40b), Some(15)); // player 2's forward
        assert_eq!(key_box(TRANSFORM_BOXES[1]), Some(29));
        assert_eq!(key_box(1027), None); // "Ok"
    }
}
