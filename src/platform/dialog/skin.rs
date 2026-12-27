//! The main menu's look for the dialogs: pieces of the player's own menu art (`febmp.bin`: a
//! count, then BMP files one after another, 16 bits a pixel) and lettering in Orbitron. Nothing
//! of the game's art is in the program; without it the dialogs keep their plain style.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont, point};
use std::sync::OnceLock;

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

/// The width of `s` in pixels, `space` between its letters.
pub fn width(s: &str, size: f32, space: f32) -> f32 {
    let font = font().as_scaled(scale(size));
    let advance: f32 = s.chars().map(|c| font.h_advance(font.glyph_id(c)) + space).sum();
    (advance - space).max(0.0)
}

/// The size and letter spacing at which `s` goes into `room` pixels, from `size` down: with a
/// pixel between letters, else none, else smaller.
pub fn fit(s: &str, room: f32, size: f32) -> (f32, f32) {
    if width(s, size, 1.0) <= room {
        return (size, 1.0);
    }
    let mut size = size;
    while size > 4.0 && width(s, size, 0.0) > room {
        size -= 0.5;
    }
    (size, 0.0)
}

/// Draws `s` from `x` on with its capitals centred on `y`; `put` gets each pixel and how much of
/// it the letter covers.
pub fn draw(s: &str, x: f32, y: f32, size: f32, space: f32, mut put: impl FnMut(i32, i32, u8)) {
    let font = font().as_scaled(scale(size));
    let capital = font.font.outline_glyph(font.scaled_glyph('H')).map_or(size * 0.72, |o| o.px_bounds().height());
    let baseline = (y + capital / 2.0).round();
    let mut x = x;
    for c in s.chars() {
        let id = font.glyph_id(c);
        if let Some(outline) = font.font.outline_glyph(id.with_scale_and_position(font.scale, point(x.round(), baseline))) {
            let at = outline.px_bounds();
            outline.draw(|dx, dy, covered| put(at.min.x as i32 + dx as i32, at.min.y as i32 + dy as i32, (covered.clamp(0.0, 1.0) * 255.0) as u8));
        }
        x += font.h_advance(id) + space;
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
    fn lettering() {
        // capitals of 9 pixels: wider for more letters and more spacing
        assert!(width("RESUME GAME", 9.0, 1.0) > width("RESUME", 9.0, 1.0));
        assert!(width("RESUME", 9.0, 1.0) > width("RESUME", 9.0, 0.0));
        // text that fits stays as it is; too wide, it is drawn closer, then smaller
        assert_eq!(fit("OK", 200.0, 9.0), (9.0, 1.0));
        let (size, space) = fit("PLAYSTATION SHADING", 80.0, 9.0);
        assert!(size < 9.0 && space == 0.0 && width("PLAYSTATION SHADING", size, space) <= 80.0, "{size} {space}");
        // letters put pixels down, a space none
        let mut lit = 0;
        draw("A", 10.0, 10.0, 9.0, 0.0, |_, _, a| lit += (a > 0) as u32);
        assert!(lit > 10);
        draw(" ", 10.0, 10.0, 9.0, 0.0, |_, _, a| assert_eq!(a, 0));
        // the German and French versions' letters are in the font
        let missing: String = "ÄÖÜÉÈÊÀÂÇÎÏÔÛÙ".chars().filter(|&c| font().glyph_id(c).0 == 0).collect();
        assert_eq!(missing, "");
    }
}
