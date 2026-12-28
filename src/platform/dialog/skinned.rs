//! The dialogs drawn in the main menu's style, where the player's menu art is (`skin.rs`): the
//! metal plate, rounded buttons that turn gold when pointed at, dark inset fields and the menu's
//! lettering. Controls stay where they are and do what they did.

use super::draw::{Canvas, caret_phase, inset, plain};
use super::extend::PAUSED_LABEL;
use super::skin::{self, Art, Image};
use crate::ver::Us;
use super::{Dialog, Kind, OV_W, ROW};

/// The lettering's colours, the main menu's own: the grey of its weapons' words, lavender on its
/// buttons (cream when lit), and the light blue of its titles.
const TEXT: u32 = 0xffb8_c0cc;
const CAPTION: u32 = 0xffa4_a8e4;
const CREAM: u32 = 0xffcc_b490;
const HEAD: u32 = 0xff93_bcf6;
const DIM: u32 = 0xff50_5888;
/// (of rims and marks)
const GOLD: u32 = 0xffff_c850;
const WELL: u32 = 0xff04_0a2a;
const SHADE: u32 = 0xff01_0414;
const RIM: u32 = 0xff1c_3a86;
const BRIGHT_RIM: u32 = 0xff1e_6ec8;
const MARK: u32 = 0xff22_d422;
const SELECT: u32 = 0xff1e_4aa8;

impl Canvas {
    /// A part [x, y, w, h] of a picture stretched (nearest pixel) over `r`, where `inside`.
    fn blit(&mut self, img: &Image, [sx, sy, sw, sh]: [i32; 4], r: [i32; 4], inside: impl Fn(i32, i32) -> bool) {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        for y in 0..h.max(0) {
            for x in 0..w.max(0) {
                let (u, v) = (sx + x * sw / w, sy + y * sh / h);
                if u >= 0 && u < img.w && v >= 0 && v < img.h && inside(r[0] + x, r[1] + y) {
                    self.put(r[0] + x, r[1] + y, img.px[(v * img.w + u) as usize]);
                }
            }
        }
    }
}

/// What the dialogs drawn last say that does not fit its place (for the checks).
pub(super) static CROWDED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Text in the menu's lettering, centred vertically in `r`: from its left (0), in its middle (1)
/// or to its right (2). Its letters and the space between them are the same everywhere.
fn words(cv: &mut Canvas, r: [i32; 4], s: &str, colour: u32, align: u8) {
    let room = r[2] - r[0];
    let w = skin::width(s);
    if w > room {
        CROWDED.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{s} ({w} in {room})"));
    }
    let x = match align {
        1 => r[0] + (room - w) / 2,
        2 => r[2] - w,
        _ => r[0],
    };
    let keep = cv.clip;
    cv.clip = [keep[0], (r[1] - 3).max(keep[1]), keep[2], (r[3] + 3).min(keep[3])];
    let mut dots = Vec::new();
    skin::draw(s, x, (r[1] + r[3]) as f32 / 2.0, |px, py, a| dots.push((px, py, a)));
    cv.lettering(&dots, colour);
    cv.clip = keep;
}

/// A text as it is typed, in `r`, with its caret while it has the focus; `whole`: selected as a
/// whole (the next letter takes its place).
fn typed(cv: &mut Canvas, r: [i32; 4], text: &str, focus: bool, whole: bool, colour: u32) {
    let t = [r[0] + 2, r[1], r[2] - 2, r[3]];
    let w = skin::width(text);
    let y = (r[1] + r[3] - 8) / 2;
    if focus && whole && !text.is_empty() {
        cv.fill([t[0] - 1, y - 1, t[0] + w + 1, y + 10], SELECT);
    }
    words(cv, t, text, colour, 0);
    if focus && caret_phase() % 2 == 0 {
        let x = (t[0] + w + if text.is_empty() { 0 } else { 2 }).min(t[2] - 1);
        cv.fill([x, y - 1, x + 1, y + 10], TEXT);
    }
}

/// A dark inset field, its lower right edge lit.
fn well(cv: &mut Canvas, r: [i32; 4], rim: u32) {
    cv.fill(r, WELL);
    cv.fill([r[0], r[1], r[2], r[1] + 1], SHADE);
    cv.fill([r[0], r[1], r[0] + 1, r[3]], SHADE);
    cv.fill([r[0], r[3] - 1, r[2], r[3]], rim);
    cv.fill([r[2] - 1, r[1], r[2], r[3]], rim);
}

/// The dialogs' corners, round like their buttons.
const CORNER: f32 = 10.0;

/// Whether a pixel is in `r` with its corners rounded by `radius`.
fn rounded(r: [i32; 4], radius: f32) -> impl Fn(i32, i32) -> bool {
    let (left, right) = (r[0] as f32 + radius, r[2] as f32 - radius);
    let (top, bottom) = (r[1] as f32 + radius, r[3] as f32 - radius);
    move |x, y| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        (px - px.max(left).min(right.max(left))).hypot(py - py.max(top).min(bottom.max(top))) <= radius
    }
}

/// Whether a pixel is in the pill shape that fills `r`.
fn pill_shape(r: [i32; 4]) -> impl Fn(i32, i32) -> bool {
    rounded(r, (r[3] - r[1]) as f32 / 2.0)
}

/// How wide the round ends of the button over `r` are.
fn pill_end(r: [i32; 4]) -> i32 {
    (20 * ((r[3] - r[1]) * 7 / 5) / 30).min((r[2] - r[0]) / 2)
}

/// The menu's button over `r`: the picture's ends and a column of it without letters, cut to the
/// pill (the picture's dark backdrop would show as a box).
fn pill(cv: &mut Canvas, art: &Art, r: [i32; 4], hot: bool) {
    let img = if hot { &art.hot } else { &art.button };
    // (the picture is 30 high with the pill in its middle: drawn taller than the control)
    let h = r[3] - r[1];
    let tall = h * 7 / 5;
    let top = r[1] - (tall - h) / 2;
    let cap = pill_end(r);
    let shape = pill_shape(r);
    cv.blit(img, [0, 0, 20, 30], [r[0], top, r[0] + cap, top + tall], &shape);
    cv.blit(img, [20, 0, 2, 30], [r[0] + cap, top, r[2] - cap, top + tall], &shape);
    cv.blit(img, [160, 0, 20, 30], [r[2] - cap, top, r[2], top + tall], &shape);
}

/// A title in its own dark field, as the menu's "CRIME WAR".
fn heading(cv: &mut Canvas, r: [i32; 4], s: &str) {
    well(cv, r, RIM);
    words(cv, inset(r, 3), s, HEAD, 1);
}

/// The menu's metal plate over a dialog's place. (Its handles are the main menu's alone.)
fn plate(cv: &mut Canvas, art: &Art, r: [i32; 4]) {
    // the plate's own metal, tiled
    let inside = rounded(r, CORNER);
    for y in (r[1]..r[3]).step_by(120) {
        for x in (r[0]..r[2]).step_by(200) {
            let (w, h) = ((r[2] - x).min(200), (r[3] - y).min(120));
            cv.blit(&art.plate, [120, 150, w, h], [x, y, x + w, y + h], &inside);
        }
    }
}

fn control(cv: &mut Canvas, d: &Dialog, art: &Art, k: usize) {
    let c = &d.controls[k];
    if !c.visible {
        return;
    }
    let r = c.rect;
    let hot = d.hot == Some(k) && c.interactive();
    let lit = hot || d.pad == Some(k);
    let fg = if c.enabled { TEXT } else { DIM };
    let beside = super::extend::drawn_text(d.template, c.id, &c.text);
    // (as the game writes it, "Resume Game" as its own pause menu does)
    let text = plain(beside.as_deref().unwrap_or(&c.text));
    match &c.kind {
        Kind::Push { .. } => {
            pill(cv, art, r, lit);
            // (clear of the round ends and their rim)
            let side = pill_end(r) / 2 + 3;
            let fg = if lit { CREAM } else if c.enabled { CAPTION } else { DIM };
            words(cv, [r[0] + side, r[1], r[2] - side, r[3]], &text, fg, 1);
        }
        Kind::Check { .. } | Kind::Radio { .. } => {
            let y = (r[1] + r[3] - 11) / 2;
            let b = [r[0], y, r[0] + 11, y + 11];
            well(cv, b, BRIGHT_RIM);
            cv.frame(b, if lit { GOLD } else { BRIGHT_RIM });
            if c.check != 0 {
                cv.fill(inset(b, 3), MARK);
            }
            words(cv, [r[0] + 16, r[1], r[2], r[3]], &text, if lit { CREAM } else { fg }, 0);
        }
        Kind::Group => {
            well(cv, [r[0], r[1] + 4, r[2], r[3]], RIM);
            words(cv, [r[0] + 4, r[1] + 7, r[2] - 4, r[1] + 17], &text, HEAD, 1);
        }
        Kind::Static if c.id == PAUSED_LABEL => heading(cv, [r[0] - 4, r[1] - 4, r[2] + 4, r[3] + 5], &text),
        Kind::Static => {
            let boxed = c.style & 0x0080_0000 != 0 || c.style & 0x1000 != 0;
            let mut t = r;
            if boxed {
                cv.fill(r, if c.inverted { GOLD } else { WELL });
                cv.frame(r, if lit { GOLD } else { BRIGHT_RIM });
                t = [r[0] + 3, r[1], r[2] - 3, r[3]];
            }
            let align = match c.style & 0x1f {
                1 => 1,
                2 => 2,
                _ => 0,
            };
            let fg = if c.inverted { WELL } else { fg };
            // (the Gamepad dialog's buttons show their pictures)
            if boxed && d.template == crate::platform::gamepad::CONTROLLER && crate::platform::gamepad::editing() {
                if let Some(cell) = super::controller_glyphs::cell(&plain(&c.text)) {
                    let player = ((r[0] + r[2]) / 2 >= (d.rect[0] + d.rect[2]) / 2) as usize;
                    let playstation = match super::controller_glyphs::style() {
                        1 => false,
                        2 => true,
                        _ => crate::platform::dinput::player_is_sony(player),
                    };
                    let size = (r[3] - r[1] - 2).clamp(1, 22);
                    cv.controller_icon(cell, playstation, t[0], (r[1] + r[3] - size) / 2, size);
                    t[0] += size + 3;
                }
            }
            // (centred words clear of what stands beside them: an action's name between key boxes)
            if align == 1 && !boxed {
                t = [t[0] + 2, t[1], t[2] - 2, t[3]];
            }
            if c.style & 0x200 != 0 || boxed {
                words(cv, t, &text, fg, align);
            } else {
                // top-aligned, one line per line of text
                for (n, line) in text.lines().enumerate() {
                    let y = t[1] + n as i32 * 10;
                    words(cv, [t[0], y, t[2], y + 9], line, fg, align);
                }
            }
        }
        Kind::Edit { .. } => {
            well(cv, r, BRIGHT_RIM);
            cv.frame(r, if d.focus == Some(k) { GOLD } else { BRIGHT_RIM });
            // (typed text as it is typed, with its caret)
            typed(cv, [r[0] + 1, r[1], r[2] - 1, r[3]], &c.text, d.focus == Some(k), false, fg);
        }
        Kind::List { items, sel, top } => {
            well(cv, r, BRIGHT_RIM);
            rows(cv, inset(r, 1), items, *sel, *top, fg);
        }
        Kind::Combo { items, sel, edit, whole, .. } => {
            let f = c.face();
            well(cv, f, BRIGHT_RIM);
            cv.frame(f, if lit || d.focus == Some(k) { GOLD } else { BRIGHT_RIM });
            let arrow = if hot { &art.arrow_hot } else { &art.arrow };
            let (right, y) = (f[2] - 3, (f[1] + f[3] - arrow.h) / 2);
            // (smaller on a narrow list, which its text needs)
            let left = right - arrow.w.min((f[2] - f[0]) / 4).max(9);
            cv.blit(arrow, [0, 0, arrow.w, arrow.h], [left, y, right, y + arrow.h], |_, _| true);
            if *edit {
                let w = [f[0] + 2, f[1] + 2, left - 2, f[3] - 2];
                typed(cv, w, &c.text, d.focus == Some(k), *whole, fg);
            } else {
                let t = items.get(*sel as usize).map_or(String::new(), |t| t.0.clone());
                words(cv, [f[0] + 5, f[1], left - 2, f[3]], &t, fg, 0);
            }
        }
        Kind::Track { lo, hi, pos } => {
            let y = (r[1] + r[3]) / 2;
            well(cv, [r[0] + 5, y - 2, r[2] - 5, y + 2], BRIGHT_RIM);
            let x = r[0] + 5 + (pos - lo) * (r[2] - r[0] - 10).max(1) / (hi - lo).max(1);
            pill(cv, art, [x - 9, y - 7, x + 10, y + 7], lit);
        }
        Kind::Other => {}
    }
}

/// A list's rows from `top`, the chosen one marked.
fn rows(cv: &mut Canvas, r: [i32; 4], items: &[(String, u32)], sel: i32, top: i32, fg: u32) {
    for (n, (t, _)) in items.iter().enumerate().skip(top.max(0) as usize) {
        let y = r[1] + 1 + (n as i32 - top) * ROW;
        if y + ROW > r[3] {
            break;
        }
        if n as i32 == sel {
            cv.fill([r[0], y, r[2], y + ROW], SELECT);
        }
        words(cv, [r[0] + 3, y, r[2] - 2, y + ROW], t, fg, 0);
    }
}

/// The frame of the menu's pictures of its weapons around `r`, outside it, so that one dialog
/// shows where it ends and the next begins: a dark gap, a bright line, two darker ones.
fn framed(cv: &mut Canvas, r: [i32; 4]) {
    const LINES: [u32; 4] = [0xff0b_172b, 0xff34_618d, 0xff17_4773, 0xff1b_3650];
    // the dialog's shape and, about it, one a pixel larger for each line
    let shapes: [_; LINES.len() + 1] = std::array::from_fn(|k| rounded(inset(r, -(k as i32)), CORNER + k as f32));
    let [x0, y0, x1, y1] = inset(r, -(LINES.len() as i32));
    for y in y0..y1 {
        for x in x0..x1 {
            if let Some(k) = shapes.iter().position(|shape| shape(x, y)).filter(|&k| k > 0) {
                cv.put(x, y, LINES[k - 1]);
            }
        }
    }
}

/// Whether the main menu is behind the dialogs: its own plate and handles would show around theirs.
pub(super) fn over_menu() -> bool {
    let m = crate::platform::mem();
    m.rd8(Us(0x499a9c).at()) != 0 && m.rd32(Us(0x511fb8).at()) == 0
}

/// The main menu dimmed, under the dialogs over it.
pub(super) fn shade(cv: &mut Canvas) {
    cv.fill([0, 0, OV_W, super::OV_H], 0xb000_0008);
}

/// One dialog, over what is drawn already.
pub(super) fn dialog(cv: &mut Canvas, d: &Dialog, art: &Art) {
    let r = d.rect;
    plate(cv, art, r);
    framed(cv, r);
    let title = plain(&d.title);
    if d.caption {
        heading(cv, [r[0] + 4, r[1] + 2, r[2] - 4, r[1] + 15], &title);
    } else if !title.is_empty() {
        // (a dialog without a bar: its title at the top, where no control is)
        let middle = (r[0] + r[2]) / 2;
        let t = [middle - 80, r[1] + 8, middle + 80, r[1] + 28];
        let free = |c: [i32; 4]| c[0] >= t[2] || c[2] <= t[0] || c[1] >= t[3] || c[3] <= t[1];
        if d.controls.iter().all(|c| !c.visible || free(c.rect)) {
            heading(cv, t, &title);
        }
    }
    for k in 0..d.controls.len() {
        control(cv, d, art, k);
    }
    // open drop-down lists go over everything
    for c in &d.controls {
        if let (Some(list), Kind::Combo { items, sel, top, .. }) = (c.drop_rect(), &c.kind) {
            well(cv, list, BRIGHT_RIM);
            cv.frame(list, BRIGHT_RIM);
            rows(cv, inset(list, 1), items, *sel, *top, TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dialog::template::Template;

    #[test]
    fn a_dialog_has_the_menus_frame_around_it() {
        let t = Template { style: 0, title: String::new(), rect: [0, 0, 100, 100], font: None, items: Vec::new() };
        let d = Dialog::new(0x00da_0100, 0, 0, &t);
        let none = || Image { w: 1, h: 1, px: vec![0] };
        let metal = 0xff11_2233;
        let art = Art { plate: Image { w: 640, h: 324, px: vec![metal; 640 * 324] }, button: none(), hot: none(), arrow: none(), arrow_hot: none() };
        let mut cv = Canvas::new(1.0);
        dialog(&mut cv, &d, &art);
        let (x, y) = ((d.rect[0] + d.rect[2]) / 2, d.rect[1]);
        // from the dialog outwards: a dark gap, a bright line, two darker ones
        let above = [1, 2, 3, 4].map(|k| cv.px[((y - k) * OV_W + x) as usize]);
        assert_eq!(above, [0xff0b_172b, 0xff34_618d, 0xff17_4773, 0xff1b_3650]);
        // round corners: nothing where a square frame's would be, no metal in the dialog's own
        let pixel = |x: i32, y: i32| cv.px[(y * OV_W + x) as usize];
        assert_eq!(pixel(d.rect[0] - 1, d.rect[1] - 1), 0);
        assert_ne!(pixel(d.rect[0], d.rect[1]), metal);
        assert_eq!(pixel(x, y + 20), metal);
    }
}
