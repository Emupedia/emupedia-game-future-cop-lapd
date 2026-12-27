//! The main menu's look for the dialogs: pieces of the player's own menu art (`febmp.bin`: a
//! count, then BMP files one after another, 16 bits a pixel) and lettering in Orbitron. Nothing
//! of the game's art is in the program; without it the dialogs keep their plain style.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont, point};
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

/// Orbitron (open licence, launcher/assets/OFL.txt), at the menu's weight.
fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut font = FontRef::try_from_slice(include_bytes!("../../../launcher/assets/Orbitron.ttf")).expect("Orbitron");
        font.set_variation(b"wght", 600.0);
        font
    })
}

/// The scale at which the font's em is `size` pixels.
fn scale(size: f32) -> PxScale {
    let font = font();
    PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0))
}

/// A letter as a pixel font has it: each pixel solid or not there, a whole number of them wide,
/// so that it stays sharp however the picture is scaled. Where its pixels are from its left edge
/// and its baseline.
struct Glyph {
    w: i32,
    pixels: Vec<(i32, i32)>,
}

/// The letter's cover of each pixel with its origin at (x, y), `squeeze` of its own width.
fn cover(c: char, squeeze: f32, x: f32, y: f32) -> Vec<(i32, i32, f32)> {
    let size = scale(MENU);
    let scale = PxScale { x: size.x * squeeze, y: size.y };
    let mut all = Vec::new();
    if let Some(outline) = font().outline_glyph(font().glyph_id(c).with_scale_and_position(scale, point(x, y))) {
        let at = outline.px_bounds();
        outline.draw(|dx, dy, covered| all.push((at.min.x as i32 + dx as i32, at.min.y as i32 + dy as i32, covered.clamp(0.0, 1.0))));
    }
    all
}

/// The pixels a letter at (x, y) has: those it covers half or more.
fn solid(c: char, squeeze: f32, x: f32, y: f32) -> Vec<(i32, i32)> {
    cover(c, squeeze, x, y).into_iter().filter(|&(_, _, covered)| covered >= 0.5).map(|(x, y, _)| (x, y)).collect()
}

/// The eighth of a pixel to move by that leaves the least half covered: there the strokes fall
/// on whole pixels.
fn best(half: impl Fn(f32) -> f32) -> f32 {
    (0..8).map(|k| k as f32 / 8.0).min_by(|&a, &b| half(a).total_cmp(&half(b))).unwrap_or(0.0)
}

fn half_covered(c: char, squeeze: f32, x: f32, y: f32) -> f32 {
    cover(c, squeeze, x, y).iter().map(|&(_, _, covered)| covered.min(1.0 - covered)).sum()
}

fn rasterize(c: char, squeeze: f32) -> Glyph {
    // (one baseline for all, by the flat bars: each letter's own would let them jump)
    let y = best(|y| "EHT".chars().map(|c| half_covered(c, 1.0, 0.0, y)).sum());
    let x = best(|x| half_covered(c, squeeze, x, y));
    let mut pixels = solid(c, squeeze, x, y);
    // (round capitals and digits reach a little past the others: an O with a row below the
    // line reads as a Q)
    if (c.is_ascii_uppercase() && !matches!(c, 'Q' | 'J')) || c.is_ascii_digit() {
        let capital = solid('H', squeeze, x, y);
        let rows = capital.iter().map(|p| p.1).min().zip(capital.iter().map(|p| p.1).max());
        if let Some((top, bottom)) = rows {
            pixels.retain(|&(_, y)| y >= top && y <= bottom);
        }
    }
    match pixels.iter().map(|p| p.0).min().zip(pixels.iter().map(|p| p.0).max()) {
        Some((left, right)) => Glyph { w: right - left + 1, pixels: pixels.into_iter().map(|(x, y)| (x - left, y)).collect() },
        // (a space)
        None => Glyph { w: (font().as_scaled(scale(MENU)).h_advance(font().glyph_id(c)) * squeeze).round() as i32, pixels: Vec::new() },
    }
}

/// `rasterize`, once for a letter and width.
fn glyph(c: char, squeeze: f32) -> Arc<Glyph> {
    static MADE: OnceLock<Mutex<HashMap<(char, u32), Arc<Glyph>>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    made.entry((c, squeeze.to_bits())).or_insert_with(|| Arc::new(rasterize(c, squeeze))).clone()
}

/// The dialogs' text: its capitals 8 pixels high, as the main menu's.
pub const MENU: f32 = 11.0;
/// The narrowest a letter is drawn where its text is too wide, of its own width.
const NARROWEST: f32 = 0.6;
/// The blank pixels between letters: fewer, and they run together.
const GAP: i32 = 1;

/// The width of `s` in pixels, its letters `squeeze` of their own width.
pub fn width(s: &str, squeeze: f32) -> f32 {
    let advance: i32 = s.chars().map(|c| glyph(c, squeeze).w + GAP).sum();
    (advance - GAP).max(0) as f32
}

/// How narrow the letters of `s` are drawn to go into `room` pixels: their height stays.
pub fn fit(s: &str, room: f32) -> f32 {
    let mut twentieths = 20;
    while twentieths as f32 / 20.0 > NARROWEST && width(s, twentieths as f32 / 20.0) > room {
        twentieths -= 1;
    }
    twentieths as f32 / 20.0
}

/// Draws `s` from `x` on with its capitals centred on `y`; `put` gets each pixel and how much of
/// it the letter covers: all of it.
pub fn draw(s: &str, x: f32, y: f32, squeeze: f32, mut put: impl FnMut(i32, i32, u8)) {
    let capital = glyph('H', 1.0).pixels.iter().map(|p| p.1).min().map_or(8.0, |top| -top as f32);
    let baseline = (y + capital / 2.0).round() as i32;
    let mut x = x.round() as i32;
    for c in s.chars() {
        let glyph = glyph(c, squeeze);
        for &(dx, dy) in &glyph.pixels {
            put(x + dx, baseline + dy, 255);
        }
        x += glyph.w + GAP;
    }
}

#[cfg(test)]
mod tests {
    /// The pixels of `s` drawn at 8, the menu's size for labels, and how much each is covered.
    fn pixels(s: &str) -> Vec<(i32, i32, u8)> {
        let mut all = Vec::new();
        draw(s, 0.0, 10.0, 1.0, |x, y, a| {
            if a > 0 {
                all.push((x, y, a))
            }
        });
        all
    }

    #[test]
    fn the_lettering_is_solid_pixels_as_the_menus() {
        let all = pixels("GAMMA (BRIGHTNESS) 16X");
        let soft = all.iter().filter(|p| p.2 != 255).count();
        assert!(all.len() > 100 && soft == 0, "{} pixels, {soft} of them half there", all.len());
    }

    #[test]
    fn letters_keep_a_blank_column_and_one_height() {
        // letter by letter: each starts right of the last one's end, with a column between
        let width_of = |s: &str| pixels(s).iter().map(|p| p.0).max().unwrap() + 1;
        for (s, first) in [("PI", "P"), ("IS", "I"), ("NI", "N")] {
            let gap = width_of(first);
            assert!(pixels(s).iter().all(|p| p.0 != gap), "{s}: column {gap} is empty");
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
        draw("H", 0.0, 10.0, 1.0, |_, y, _| {
            rows.insert(y);
        });
        assert_eq!(rows.len(), 8, "{rows:?}");
    }

    #[test]
    fn letters_that_look_alike_stay_apart() {
        let shape = |s: &str, squeeze: f32| {
            let mut all = Vec::new();
            draw(s, 0.0, 10.0, squeeze, |x, y, _| all.push((x, y)));
            all.sort();
            all
        };
        for squeeze in [1.0, 0.8] {
            for (a, b) in [("R", "P"), ("Q", "O"), ("3", "7"), ("(", "I"), ("B", "8")] {
                assert_ne!(shape(a, squeeze), shape(b, squeeze), "{a} and {b} at {squeeze}");
            }
        }
    }

    #[test]
    fn lettering() {
        assert!(width("RESUME GAME", 1.0) > width("RESUME", 1.0));
        // text that fits stays as it is; too wide, its letters are narrower, as high
        assert_eq!(fit("OK", 200.0), 1.0);
        let squeeze = fit("PLAYSTATION SHADING", 140.0);
        assert!(squeeze < 1.0 && width("PLAYSTATION SHADING", squeeze) <= 140.0, "{squeeze}");
        let rows = |squeeze: f32| {
            let mut all = std::collections::BTreeSet::new();
            draw("HEFT", 0.0, 10.0, squeeze, |_, y, _| {
                all.insert(y);
            });
            all
        };
        assert_eq!(rows(squeeze), rows(1.0));
        // letters put pixels down, a space none
        let mut lit = 0;
        draw("A", 10.0, 10.0, 1.0, |_, _, a| lit += (a > 0) as u32);
        assert!(lit > 10);
        draw(" ", 10.0, 10.0, 1.0, |_, _, a| assert_eq!(a, 0));
        // the German and French versions' letters are in the font
        let missing: String = "ÄÖÜÉÈÊÀÂÇÎÏÔÛÙ".chars().filter(|&c| font().glyph_id(c).0 == 0).collect();
        assert_eq!(missing, "");
    }
}
