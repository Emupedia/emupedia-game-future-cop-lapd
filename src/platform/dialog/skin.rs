//! The main menu's look for the dialogs: pieces of the player's own menu art (`febmp.bin`: a
//! count, then BMP files one after another, 16 bits a pixel) and lettering in Orbitron. Nothing
//! of the game's art is in the program; without it the dialogs keep their plain style.

use ab_glyph::{Font, FontRef, PxScale, VariableFont, point};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A picture of febmp.bin: ARGB words, the top row first.
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// The pieces the dialogs are drawn with.
pub struct Art {
    /// the metal plate with its handles
    pub plate: Image,
    /// a button, and pointed at
    pub button: Image,
    pub hot: Image,
    /// a drop-down's arrow, and pointed at
    pub arrow: Image,
    pub arrow_hot: Image,
}

/// (place in febmp.bin, width, height)
const PLATE: (usize, i32, i32) = (64, 640, 324);
const BUTTON: (usize, i32, i32) = (81, 180, 30);
const HOT: (usize, i32, i32) = (82, 180, 30);
const ARROW: (usize, i32, i32) = (124, 21, 11);
const ARROW_HOT: (usize, i32, i32) = (125, 21, 11);

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The BMP files of febmp.bin; none if it is not that.
fn files(data: &[u8]) -> Vec<&[u8]> {
    let Some(count) = word(data, 0) else { return Vec::new() };
    let mut all = Vec::new();
    let mut at = 4;
    for _ in 0..count {
        let file = word(data, at + 2).and_then(|size| data.get(at..at + size as usize)).filter(|f| f.len() > 6 && f.starts_with(b"BM"));
        let Some(file) = file else { return Vec::new() };
        all.push(file);
        at += file.len();
    }
    all
}

/// A 16-bit BMP (5 bits a colour), its bottom row first in the file.
fn bmp(b: &[u8]) -> Option<Image> {
    let start = word(b, 10)? as usize;
    let (w, h) = (word(b, 18)? as i32, word(b, 22)? as i32);
    if b.get(28..30)? != [16, 0] || !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
        return None;
    }
    let row = (w as usize * 2 + 3) & !3;
    let bits = b.get(start..start.checked_add(row * h as usize)?)?;
    let colour = |v: u16, shift: u32| ((v >> shift) & 31) as u32 * 255 / 31;
    let px = bits
        .chunks_exact(row)
        .rev()
        .flat_map(|line| line[..w as usize * 2].chunks_exact(2))
        .map(|p| {
            let v = u16::from_le_bytes([p[0], p[1]]);
            0xff00_0000 | colour(v, 10) << 16 | colour(v, 5) << 8 | colour(v, 0)
        })
        .collect();
    Some(Image { w, h, px })
}

/// The pieces out of febmp.bin; None where one is not the picture expected at its place.
pub fn parse(data: &[u8]) -> Option<Art> {
    let all = files(data);
    let take = |(at, w, h): (usize, i32, i32)| bmp(all.get(at)?).filter(|i| i.w == w && i.h == h);
    Some(Art { plate: take(PLATE)?, button: take(BUTTON)?, hot: take(HOT)?, arrow: take(ARROW)?, arrow_hot: take(ARROW_HOT)? })
}

static ART: OnceLock<Option<Art>> = OnceLock::new();

/// Reads the art from the game's folder, once. In the browser the file is fetched while the
/// thread waits: done where a dialog opens, before anything is drawn.
pub fn preload() {
    if ART.get().is_some() {
        return;
    }
    let Some(game) = crate::platform::game_dir_set() else { return };
    let file = crate::host::fs::read_dir(game).into_iter().flatten().flatten().find(|e| e.file_name().eq_ignore_ascii_case("febmp.bin"));
    let art = file.and_then(|f| crate::host::fs::read(f.path()).ok()).and_then(|data| parse(&data));
    if art.is_none() {
        crate::platform::log!("no menu art in febmp.bin: the dialogs stay plain");
    }
    let _ = ART.set(art);
}

/// The art, if `preload` found it.
pub fn art() -> Option<&'static Art> {
    ART.get()?.as_ref()
}

/// Orbitron (open licence, launcher/assets/OFL.txt), its strokes as thin as the main menu's.
fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut font = FontRef::try_from_slice(include_bytes!("../../../launcher/assets/Orbitron.ttf")).expect("Orbitron");
        font.set_variation(b"wght", 400.0);
        font
    })
}

/// The lettering's capitals in the menu's pixels, as the main menu's.
const CAP: f32 = 8.0;
/// The main menu's letters are wider than Orbitron's, by this.
pub const STRETCH: f32 = 1.15;
/// The narrowest a letter is drawn where its text is too wide, of Orbitron's own width.
const NARROWEST: f32 = 0.65;
/// The blank pixels between letters: apart as the main menu's, and where room is short closer.
pub const GAP: i32 = 3;

/// A letter's ink in the font's units: its left edge, its top (up from the line) and its width.
/// A space has none.
fn ink(c: char) -> Option<(f32, f32, f32)> {
    let bounds = font().outline(font().glyph_id(c))?.bounds;
    Some((bounds.min.x, bounds.min.y.max(bounds.max.y), bounds.max.x - bounds.min.x))
}

/// A capital's height in the font's units.
fn cap_units() -> f32 {
    static CAPITAL: OnceLock<f32> = OnceLock::new();
    *CAPITAL.get_or_init(|| ink('H').map_or(720.0, |h| h.1))
}

/// The width of `c` in the menu's pixels, `squeeze` of its own.
fn letter_width(c: char, squeeze: f32) -> f32 {
    let units = ink(c).map_or_else(|| font().h_advance_unscaled(font().glyph_id(c)), |i| i.2);
    units * CAP / cap_units() * squeeze
}

/// The width of `s` in the menu's pixels, its letters `squeeze` of their own width, `gap` apart.
pub fn width_at(s: &str, squeeze: f32, gap: i32) -> f32 {
    let advance: f32 = s.chars().map(|c| letter_width(c, squeeze) + gap as f32).sum();
    (advance - gap as f32).max(0.0)
}

/// The width of `s` in the lettering's own spacing.
#[cfg(test)]
fn width(s: &str, squeeze: f32) -> f32 {
    width_at(s, squeeze, GAP)
}

/// How `s` is drawn to go into `room` pixels: the letters' width of their own, and the pixels
/// between them. They move together before they get narrower; their height stays.
pub fn fit(s: &str, room: f32) -> (f32, i32) {
    for gap in (1..=GAP).rev() {
        if width_at(s, STRETCH, gap) <= room {
            return (STRETCH, gap);
        }
    }
    let mut squeeze = STRETCH;
    while squeeze > NARROWEST && width_at(s, squeeze, 1) > room {
        squeeze = (squeeze - 0.05).max(NARROWEST);
    }
    (squeeze, 1)
}

/// A letter drawn at the window's pixels, from its ink's left edge on the line: where its pixels
/// are and how much of each it covers.
struct Glyph {
    pixels: Vec<(i32, i32, u8)>,
}

/// The cover at and above which a pixel is full, and at and below which it is not there: what is
/// between is shaded.
const FULL: f32 = 0.85;
const NONE: f32 = 0.1;

/// `c` with its ink `wide` window pixels wide and capitals `high`: its upright strokes and flat
/// bars at its edges then fall on whole pixels.
fn rasterize(c: char, wide: i32, high: i32) -> Glyph {
    let Some((left, _, units)) = ink(c) else { return Glyph { pixels: Vec::new() } };
    let (fx, fy) = (wide as f32 / units, high as f32 / cap_units());
    // (ab_glyph's scale is by the font's whole height)
    let em = font().height_unscaled();
    let scale = PxScale { x: fx * em, y: fy * em };
    let mut pixels = Vec::new();
    if let Some(outline) = font().outline_glyph(font().glyph_id(c).with_scale_and_position(scale, point(-left * fx, 0.0))) {
        let at = outline.px_bounds();
        outline.draw(|dx, dy, covered| {
            let a = (((covered - NONE) / (FULL - NONE)).clamp(0.0, 1.0) * 255.0).round() as u8;
            if a >= 32 {
                pixels.push((at.min.x as i32 + dx as i32, at.min.y as i32 + dy as i32, a));
            }
        });
    }
    // (round capitals and digits reach a little past the others: a faint row more on them)
    if (c.is_ascii_uppercase() && !matches!(c, 'Q' | 'J')) || c.is_ascii_digit() {
        pixels.retain(|&(_, y, _)| y >= -high && y < 0);
    }
    Glyph { pixels }
}

/// `rasterize`, once for a letter and size.
fn glyph(c: char, wide: i32, high: i32) -> Arc<Glyph> {
    static MADE: OnceLock<Mutex<HashMap<(char, i32, i32), Arc<Glyph>>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    made.entry((c, wide, high)).or_insert_with(|| Arc::new(rasterize(c, wide, high))).clone()
}

/// Draws `s` from `x` on with its capitals centred on `y` (the menu's pixels), straight at the
/// window's pixels, `scale` of them to one of the menu's, so that no stroke is thicker in one place
/// than in another: `put` gets each of those pixels and how much of it the letter covers.
pub fn draw(s: &str, x: f32, y: f32, squeeze: f32, gap: i32, scale: f32, mut put: impl FnMut(i32, i32, u8)) {
    let high = (CAP * scale).round().max(1.0) as i32;
    let line = ((y + CAP / 2.0) * scale).round() as i32;
    let mut pen = x;
    for c in s.chars() {
        let wide = letter_width(c, squeeze);
        let left = (pen * scale).round() as i32;
        for &(dx, dy, a) in &glyph(c, (wide * scale).round().max(1.0) as i32, high).pixels {
            put(left + dx, line + dy, a);
        }
        pen += wide + gap as f32;
    }
}

#[cfg(test)]
mod tests {
    /// The pixels of `s` drawn at 8, the menu's size for labels, and how much each is covered.
    fn pixels(s: &str) -> Vec<(i32, i32, u8)> {
        let mut all = Vec::new();
        draw(s, 0.0, 10.0, 1.0, GAP, 1.0, |x, y, a| {
            if a > 0 {
                all.push((x, y, a))
            }
        });
        all
    }

    #[test]
    fn the_lettering_is_smoothed_as_the_menus() {
        // shaded edges, as the main menu's own lettering has, and strokes that stay full
        let all = pixels("GAMMA (BRIGHTNESS) 16X");
        let soft = all.iter().filter(|p| p.2 != 255).count();
        let full = all.len() - soft;
        assert!(soft > all.len() / 10, "{} pixels, {soft} of them shaded", all.len());
        assert!(full > all.len() / 2, "{} pixels, {full} of them full", all.len());
        // no haze: what is nearly not there is not there
        assert!(all.iter().all(|p| p.2 >= 32), "{:?}", all.iter().map(|p| p.2).min());
    }

    #[test]
    fn letters_are_as_wide_and_apart_as_the_main_menus() {
        // "NEW GAME" on the main menu's button is 95 pixels wide
        let wide = width("NEW GAME", STRETCH);
        assert!((90.0..=100.0).contains(&wide), "{wide}");
        assert!((width("HH", STRETCH) - 2.0 * width("H", STRETCH) - 3.0).abs() < 0.01);
        // a text too wide for that moves its letters together before it narrows them
        let roomy = width("PLAYSTATION", STRETCH);
        let (squeeze, gap) = fit("PLAYSTATION", roomy - 5.0);
        assert_eq!((squeeze, gap), (STRETCH, 2));
        assert!(width_at("PLAYSTATION", squeeze, gap) <= roomy - 5.0);
    }

    #[test]
    fn bars_are_as_thick_wherever_a_word_stands() {
        // at 2.1 window pixels to one of the menu's: stretched from its 640x480 a bar would be 2
        // pixels thick in one place and 3 in another
        let middle = (width("E", STRETCH) * 2.1 / 2.0) as i32;
        let mut bars: Vec<f32> = Vec::new();
        for y in 10..30 {
            let mut column = std::collections::BTreeMap::new();
            draw("E", 0.0, y as f32, STRETCH, GAP, 2.1, |px, py, a| {
                if px == middle {
                    column.insert(py, a as f32 / 255.0);
                }
            });
            let mut last = None;
            for (row, a) in column {
                if last != Some(row - 1) {
                    bars.push(0.0);
                }
                *bars.last_mut().unwrap() += a;
                last = Some(row);
            }
        }
        assert_eq!(bars.len(), 60, "three bars each: {bars:?}");
        let (thin, thick) = bars.iter().fold((f32::MAX, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(thick - thin < 0.5, "bars of {thin} to {thick} pixels");
    }

    #[test]
    fn letters_keep_a_blank_column_and_one_height() {
        // letter by letter: each starts right of the last one's end, with a column between
        // (a shaded edge may reach into it, a stroke not)
        let width_of = |s: &str| pixels(s).iter().filter(|p| p.2 >= 128).map(|p| p.0).max().unwrap() + 1;
        for (s, first) in [("PI", "P"), ("IS", "I"), ("NI", "N")] {
            let gap = width_of(first);
            assert!(pixels(s).iter().all(|p| p.0 != gap || p.2 < 128), "{s}: column {gap} is empty");
        }
        // a round capital is no taller than a square one (an O with a row below reads as a Q)
        let rows = |s: &str| {
            let all = pixels(s);
            (all.iter().map(|p| p.1).min().unwrap(), all.iter().map(|p| p.1).max().unwrap())
        };
        for round in ["O", "S", "C", "G", "0", "6"] {
            assert_eq!(rows(round), rows("H"), "{round}");
        }
    }

    use super::*;

    /// A 16-bit BMP of w x h pixels, `px` top row first (stored bottom row first).
    fn file(w: u32, h: u32, px: &[u16]) -> Vec<u8> {
        let row = ((w * 2 + 3) & !3) as usize;
        let mut b = b"BM".to_vec();
        b.extend((54 + row as u32 * h).to_le_bytes());
        b.extend([0; 4]);
        b.extend(54u32.to_le_bytes());
        b.extend(40u32.to_le_bytes());
        b.extend(w.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.resize(54, 0);
        for y in (0..h).rev() {
            let at = b.len();
            for x in 0..w {
                b.extend(px[(y * w + x) as usize].to_le_bytes());
            }
            b.resize(at + row, 0);
        }
        b
    }

    #[test]
    fn pictures_of_febmp() {
        // two pictures, one after another, after their count
        let mut data = 2u32.to_le_bytes().to_vec();
        data.extend(file(3, 2, &[0x7c00, 0x03e0, 0x001f, 0, 0x7fff, 0]));
        data.extend(file(1, 1, &[0x001f]));
        let all = files(&data);
        assert_eq!(all.len(), 2);
        let first = bmp(all[0]).unwrap();
        assert_eq!((first.w, first.h), (3, 2));
        // red, green, blue; black, white, black: the top row first, opaque
        assert_eq!(first.px, [0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0xff00_0000, 0xffff_ffff, 0xff00_0000]);
        assert_eq!(bmp(all[1]).unwrap().px, [0xff00_00ff]);
        // cut short: no picture, no panic
        assert!(bmp(&all[0][..60]).is_none());
        assert!(files(&data[..20]).is_empty());
        // without the menu's pictures at their places: the plain style
        assert!(parse(&data).is_none());
    }

    #[test]
    fn the_lettering_is_as_big_as_the_main_menus() {
        // the capitals of "NEW GAME" and the others there are 8 pixels high
        let mut rows = std::collections::BTreeSet::new();
        draw("H", 0.0, 10.0, 1.0, GAP, 1.0, |_, y, _| {
            rows.insert(y);
        });
        assert_eq!(rows.len(), 8, "{rows:?}");
    }

    #[test]
    fn letters_that_look_alike_stay_apart() {
        // (by their shades too: a smoothed letter's curve is in them)
        let shape = |s: &str, squeeze: f32, scale: f32| {
            let mut all = Vec::new();
            draw(s, 0.0, 10.0, squeeze, GAP, scale, |x, y, a| all.push((x, y, a / 64)));
            all.sort();
            all
        };
        for (squeeze, scale) in [(STRETCH, 1.0), (0.8, 1.0), (STRETCH, 2.1), (0.8, 2.1)] {
            for (a, b) in [("R", "P"), ("Q", "O"), ("3", "7"), ("(", "I"), ("B", "8")] {
                assert_ne!(shape(a, squeeze, scale), shape(b, squeeze, scale), "{a} and {b} at {squeeze}, {scale}");
            }
        }
    }

    #[test]
    fn lettering() {
        assert!(width("RESUME GAME", 1.0) > width("RESUME", 1.0));
        // text that fits stays as it is; too wide, its letters are narrower, as high
        assert_eq!(fit("OK", 200.0), (STRETCH, GAP));
        let (squeeze, gap) = fit("PLAYSTATION SHADING", 140.0);
        assert!(squeeze < 1.0 && width_at("PLAYSTATION SHADING", squeeze, gap) <= 140.0, "{squeeze}");
        let rows = |squeeze: f32| {
            let mut all = std::collections::BTreeSet::new();
            draw("HEFT", 0.0, 10.0, squeeze, GAP, 1.0, |_, y, _| {
                all.insert(y);
            });
            all
        };
        assert_eq!(rows(squeeze), rows(1.0));
        // letters put pixels down, a space none
        let mut lit = 0;
        draw("A", 10.0, 10.0, 1.0, GAP, 1.0, |_, _, a| lit += (a > 0) as u32);
        assert!(lit > 10);
        draw(" ", 10.0, 10.0, 1.0, GAP, 1.0, |_, _, a| assert_eq!(a, 0));
        // the German and French versions' letters are in the font
        let missing: String = "ÄÖÜÉÈÊÀÂÇÎÏÔÛÙ".chars().filter(|&c| font().glyph_id(c).0 == 0).collect();
        assert_eq!(missing, "");
    }
}
