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

/// The lettering is the menu's own compact one (its weapons' names, "Firing Rate:"), made with
/// Orbitron (open licence, launcher/assets/OFL.txt) laid over it: its letters are the menu's at
/// this weight, capitals this high with their foot this far into a row, each a little wider
/// (`widening`), always the same pixels between them. All in the menu's 640x480, smoothed at the
/// edges as the art is, and stretched with it.
fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut font = FontRef::try_from_slice(include_bytes!("../../../launcher/assets/Orbitron.ttf")).expect("Orbitron");
        font.set_variation(b"wght", 500.0);
        font
    })
}

const CAP: f32 = 5.75;
const FOOT: f32 = 0.625;
/// The blank pixels between letters, and a space's own (with the gaps at its sides, 7 between
/// words).
const GAP: i32 = 2;
const SPACE: i32 = 3;

/// How much wider the menu's letter is than Orbitron's.
fn widening(c: char) -> f32 {
    match c {
        'M' => 1.55,
        'D' | 'm' | 't' => 1.3,
        'C' | 'G' => 1.25,
        'L' | 'c' | 'k' => 1.0,
        'V' | 'l' | 'v' => 0.95,
        'W' | 'w' => 1.05,
        'a' | 'e' | 'g' | 'h' => 1.1,
        '-' => 0.9,
        _ if c.is_uppercase() || c.is_ascii_digit() => 1.2,
        _ => 1.15,
    }
}

/// A letter in the menu's pixels: its width, and each pixel it covers, from its left edge and the
/// row its foot is in.
struct Glyph {
    w: i32,
    pixels: Vec<(i32, i32, u8)>,
}

fn rasterize(c: char) -> Glyph {
    let id = font().glyph_id(c);
    let Some(bounds) = font().outline(id).map(|o| o.bounds) else {
        return Glyph { w: SPACE, pixels: Vec::new() };
    };
    let capital = font().outline(font().glyph_id('H')).map_or(720.0, |h| (h.bounds.max.y - h.bounds.min.y).abs());
    let (units, unit) = (bounds.max.x - bounds.min.x, CAP / capital);
    // (a whole number of pixels wide: each letter is the same wherever it stands)
    let w = (units * unit * widening(c)).round().max(1.0);
    let em = font().height_unscaled();
    let (fx, fy) = (w / units, unit);
    let scale = PxScale { x: fx * em, y: fy * em };
    let mut pixels = Vec::new();
    if let Some(outline) = font().outline_glyph(id.with_scale_and_position(scale, point(-bounds.min.x * fx, FOOT))) {
        let at = outline.px_bounds();
        outline.draw(|dx, dy, covered| {
            // (the art's edges are a little lighter than the cover)
            let a = (covered.clamp(0.0, 1.0).powf(1.2) * 255.0).round() as u8;
            if a >= 16 {
                pixels.push((at.min.x as i32 + dx as i32, at.min.y as i32 + dy as i32, a));
            }
        });
    }
    Glyph { w: w as i32, pixels }
}

/// `rasterize`, once for a letter.
fn glyph(c: char) -> Arc<Glyph> {
    static MADE: OnceLock<Mutex<HashMap<char, Arc<Glyph>>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    made.entry(c).or_insert_with(|| Arc::new(rasterize(c))).clone()
}

/// The width of `s` in the menu's pixels.
pub fn width(s: &str) -> i32 {
    let advance: i32 = s.chars().map(|c| glyph(c).w + GAP).sum();
    (advance - GAP).max(0)
}

/// Draws `s` from `x` on with its capitals centred on `y`: `put` gets each pixel of the menu's
/// and how much of it the letter covers.
pub fn draw(s: &str, x: i32, y: f32, mut put: impl FnMut(i32, i32, u8)) {
    let row = (y + CAP / 2.0 - FOOT).round() as i32;
    let mut pen = x;
    for c in s.chars() {
        let glyph = glyph(c);
        for &(dx, dy, a) in &glyph.pixels {
            put(pen + dx, row + dy, a);
        }
        pen += glyph.w + GAP;
    }
}

#[cfg(test)]
mod tests {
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

    /// Our letters laid over the menu's own, on its pictures of the weapons: run with the player's
    /// files (`FCOP_DATA=... cargo test --lib skin:: -- --include-ignored`).
    #[test]
    #[ignore]
    fn the_letters_coincide_with_the_menus_own() {
        let dir = std::path::PathBuf::from(std::env::var("FCOP_DATA").expect("FCOP_DATA: the game's files"));
        let data = std::fs::read(dir.join("FCopLAPD").join("febmp.bin")).expect("febmp.bin");
        let all = files(&data);
        let lum = |p: u32| (3 * ((p >> 16) & 255) + 6 * ((p >> 8) & 255) + (p & 255)) as f32 / 10.0;
        // (picture, line, what it says; "Riot Shield"'s is drawn half a row higher than the rest)
        let lines = [
            (124, 0, "Shockwave Generator"), (124, 1, "Firing Rate:"), (124, 2, "Damage:"), (75, 0, "Powered Mini-Gun"),
            (79, 0, "Mortar Launcher"), (14, 0, "Concussion Beam"), (40, 0, "Hell Fire 2000"), (57, 0, "Gatling Laser"),
        ];
        let (mut worst, mut widths) = (0.0f32, Vec::new());
        for (id, line, text) in lines {
            let img = bmp(all[id - 1]).unwrap();
            let ink_row = |y: i32| (0..74).any(|x| lum(img.px[(y * img.w + x) as usize]) > 45.0);
            let top = (0..img.h).find(|&y| ink_row(y)).unwrap() - 1 + 12 * line;
            let (w, h) = (if line == 0 { img.w } else { 74 }, 11);
            let theirs: Vec<f32> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| lum(img.px[((top + y).min(img.h - 1) * img.w + x) as usize])).collect();
            let mut sorted = theirs.clone();
            sorted.sort_by(f32::total_cmp);
            let (bg, fg) = (sorted[sorted.len() / 10], sorted[sorted.len() * 995 / 1000]);
            let theirs: Vec<f32> = theirs.iter().map(|&l| ((l - bg) / (fg - bg)).clamp(0.0, 1.0)).collect();
            let inked = |x: i32| (0..h).any(|y| theirs[(y * w + x) as usize] > 0.3);
            let (first, last) = ((0..w).find(|&x| inked(x)).unwrap(), (0..w).rfind(|&x| inked(x)).unwrap());
            widths.push((text, width(text) as f32, (last - first + 1) as f32));
            // each letter where it coincides best, one after another
            let (mut right, mut error, mut ink) = (first, 0.0f32, 0.0f32);
            for c in text.chars() {
                if c == ' ' {
                    right += 4;
                    continue;
                }
                let mut best = (f32::MAX, 0.0, right);
                for x in right - 2..=right + 2 {
                    for y in 5..=9 {
                        let mut ours = vec![0.0f32; (w * h) as usize];
                        draw(&c.to_string(), x, y as f32, |px, py, a| {
                            if (0..w).contains(&px) && (0..h).contains(&py) {
                                ours[(py * w + px) as usize] = a as f32 / 255.0;
                            }
                        });
                        let (mut e, mut n) = (0.0f32, 0.0f32);
                        for py in 0..h {
                            for px in (x - 1).max(0)..(x + width(&c.to_string()) + 1).min(w) {
                                let (a, b) = (theirs[(py * w + px) as usize], ours[(py * w + px) as usize]);
                                e += (a - b) * (a - b);
                                n += a * a;
                            }
                        }
                        if n > 0.3 && e / n < best.0 {
                            best = (e / n, n, x + width(&c.to_string()) + 2);
                        }
                    }
                }
                error += best.0 * best.1;
                ink += best.1;
                right = best.2;
            }
            println!("{text:22} {:.3}", error / ink);
            worst = worst.max(error / ink);
        }
        assert!(worst < 0.3, "the letters lie beside the menu's: {worst} of their ink differs");
        for (text, ours, theirs) in widths {
            assert!((ours - theirs).abs() <= (theirs * 0.05).max(2.0), "{text}: {ours} wide, the menu's {theirs}");
        }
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

    /// The pixels of `s` drawn from the left edge, and how much each is covered.
    fn pixels(s: &str) -> Vec<(i32, i32, u8)> {
        let mut all = Vec::new();
        draw(s, 0, 10.0, |x, y, a| all.push((x, y, a)));
        all.sort();
        all
    }

    #[test]
    fn every_letter_and_the_space_between_them_are_the_same_everywhere() {
        let one = glyph('a').w;
        assert_eq!(width("aaa"), 3 * one + 2 * 2);
        assert_eq!(width("Select Default Profile"), width("Select") + width("Default") + width("Profile") + 2 * (SPACE + 4));
        let moved = |k: i32| pixels("a").into_iter().map(|(x, y, a)| (x + k * (one + 2), y, a)).collect::<Vec<_>>();
        let mut three = [moved(0), moved(1), moved(2)].concat();
        three.sort();
        assert_eq!(pixels("aaa"), three);
    }

    #[test]
    fn the_lettering_is_the_menus_compact_one() {
        // capitals five rows and a half, with shaded edges as the art's
        let h = pixels("H");
        let full: std::collections::BTreeSet<i32> = h.iter().filter(|p| p.2 > 200).map(|p| p.1).collect();
        let any: std::collections::BTreeSet<i32> = h.iter().map(|p| p.1).collect();
        assert!(full.len() == 5 && (6..=7).contains(&any.len()), "{full:?} of {any:?}");
        assert!(pixels("GAMMA").iter().any(|p| (32..200).contains(&p.2)), "no shade");
    }

    #[test]
    fn letters_that_look_alike_stay_apart() {
        for (a, b) in [("R", "P"), ("Q", "O"), ("3", "7"), ("(", "I"), ("B", "8"), ("o", "c"), ("i", "l")] {
            let shades = |s: &str| pixels(s).into_iter().map(|(x, y, a)| (x, y, a / 64)).collect::<Vec<_>>();
            assert_ne!(shades(a), shades(b), "{a} and {b}");
        }
    }

    #[test]
    fn lettering() {
        assert!(width("Resume Game") > width("Resume"));
        // letters put pixels down, a space none
        assert!(pixels("A").len() > 10);
        assert!(pixels(" ").is_empty());
        // the German and French versions' letters are in the font
        let missing: String = "ÄÖÜÉÈÊÀÂÇÎÏÔÛÙäöüéèêàâçîïôûùß".chars().filter(|&c| font().glyph_id(c).0 == 0).collect();
        assert_eq!(missing, "");
    }
}
