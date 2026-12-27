//! The game's display list walker for the software renderer (0x40cc30) in Rust; `walk.rs` is
//! its Glide counterpart. Each record of the frame's list is a point, line, polygon or sprite
//! in 2560x1920 units: left out when it is off the screen, its corners brought to the screen's
//! size (in place, as the game does) and handed to the drawer of its kind. The polygon drawer
//! (0x40d3d0, with the quad split 0x4101d0) is here too: it draws through `sw_raster` without
//! a call into the game's code; its other fillers and the other drawers are still the game's.
//! The picture's copy to the screen (0x415130) is here too.
//!
//! `FCOP_SW` as for `sw_raster`: 0 the game's code, `walk` both on every frame and counting
//! where the screen or the records differ (the browser's checks switch it by `set_mode`).

use super::{guest_call, log, mem, sw_raster};
use crate::rt::{Cpu, EAX, ESP, Memory, call_original};
use crate::ver::Us;
use std::sync::atomic::{AtomicU32, Ordering};

pub const WALKER: Us = Us(0x40cc30);
/// The game's resolution index: which of its modes the screen has.
const RESOLUTION: Us = Us(0x511e58);
/// A byte: flat shading for the textured polygons whose corners have colours of their own.
const FLATTEN: Us = Us(0x511f78);
const SCREEN: Us = Us(0x511dc4);
const PITCH: Us = Us(0x511f98);
const WIDTH: Us = Us(0x49fb70);
const HEIGHT: Us = Us(0x49fb74);
/// The polygon being drawn: its texture and colours, and its vertices (32 bytes each).
const TEXTURE: Us = Us(0x48cca4);
const COLOURS: Us = Us(0x48cca8);
const VERTICES: Us = Us(0x511d40);
/// A float: a texture coordinate's byte in 16.16.
const UV_SCALE: Us = Us(0x4845f0);
/// A byte: the screen's colours are 565, not 555.
const FORMAT_565: Us = Us(0x511ee0);
/// The game's other fillers of a polygon (record, top corner, first and last line, corners,
/// the first line's place on the screen), the last with one more: what draws a line of it.
const FILL_A: Us = Us(0x40f9d0);
const FILL_B: Us = Us(0x40f3c0);
const FILL_C: Us = Us(0x40fdd0);
const FILL_D: Us = Us(0x40e9e0);
const FILL_LINES: Us = Us(0x40e5d0);
/// The drawers by kind: the records without corners (0), points, lines, polygons, sprites.
const CONTROL: Us = Us(0x4112f0);
const POINT: Us = Us(0x411090);
const LINE: Us = Us(0x410be0);
const SPRITE: Us = Us(0x4102d0);
const BLOCK: Us = Us(0x410520);
/// A record's bytes.
const RECORD: usize = 0x38;

/// Frames compared, frames that differed, then, of the polygons of those frames, how many went
/// each way: the triangle types 0...14, the other fillers 15...19 (0x40f9d0, 0x40f3c0, 0x40fdd0,
/// 0x40e9e0, 0x40e5d0), and 20 the split quads; 21 the picture's copies looked at, 22 those
/// that left other bytes.
const COUNTED: usize = 25;
static COUNTS: [AtomicU32; COUNTED] = [const { AtomicU32::new(0) }; COUNTED];

fn count(branch: usize) {
    if sw_raster::mode() == sw_raster::WALK_CHECK {
        COUNTS[2 + branch].fetch_add(1, Ordering::Relaxed);
    }
}

pub fn counts() -> [u32; COUNTED] {
    std::array::from_fn(|k| COUNTS[k].load(Ordering::Relaxed))
}

/// The hook of 0x40cc30 (cdecl, the list's first record).
pub fn walker(c: &mut Cpu) {
    match sw_raster::mode() {
        sw_raster::RUST => {
            let list = mem().rd32(c.r[ESP] + 4);
            walk(c, list);
            c.r[ESP] += 4;
        }
        sw_raster::WALK_CHECK => compare(c),
        _ => call_original(c, WALKER.at()),
    }
}

/// The game's copy of the software renderer's picture to the screen (0x415130).
pub const COPY: Us = Us(0x415130);

/// The hook of 0x415130. The game moves its rows through the FPU, 8 bytes a load and a store,
/// which is slow translated: the same steps here, the rows copied as memory. Shown by a flip
/// instead, or not at all: the game's own.
pub fn copy(c: &mut Cpu) {
    let m = mem();
    let set = |a: u32| m.rd8(Us(a).at()) != 0;
    if !(set(0x4a0038) && (!set(0x4a0060) || set(0x49fe98)) && !set(0x4a0044) && set(0x4c9874)) {
        call_original(c, COPY.at());
        return;
    }
    if sw_raster::mode() >= sw_raster::CHECK {
        // the game's own, and its rows against what they were copied from
        call_original(c, COPY.at());
        count(21);
        if rows(m).any(|(from, to, n)| m.slice(from, n) != m.slice(to, n)) {
            count(22);
            log!("sw: copy differs");
        }
        return;
    }
    let mut shown = false;
    if guest_call(c, Us(0x414e80).at(), &[]) == 0 {
        // (not 0: the screen cannot be locked)
        if guest_call(c, Us(0x414fa0).at(), &[]) == 0 {
            for (from, to, n) in rows(m) {
                m.slice(to, n).copy_from_slice(m.slice(from, n));
            }
            guest_call(c, Us(0x415080).at(), &[]);
            shown = true;
        }
        guest_call(c, Us(0x414f50).at(), &[]);
    }
    c.r[EAX] = c.r[EAX] & !0xff | shown as u32;
    c.r[ESP] += 4;
}

/// The rows the copy moves: from, to, bytes.
fn rows(m: &Memory) -> impl Iterator<Item = (u32, u32, usize)> {
    let rd = |a: u32| m.rd32(Us(a).at());
    // the part of the screen: left, top, right, bottom
    let (x0, y0, x1, y1) = (rd(0x49fed0), rd(0x49fed4), rd(0x49fed8), rd(0x49fedc));
    let (to_pitch, from_pitch) = (rd(0x511f7c), rd(PITCH.0));
    let to = rd(0x511f4c).wrapping_add(y0.wrapping_mul(to_pitch)).wrapping_add(x0.wrapping_mul(2));
    let from = rd(0x511f64).wrapping_add(rd(0x4a004c).wrapping_mul(from_pitch)).wrapping_add(rd(0x4a0048).wrapping_mul(2));
    let bytes = (x1.wrapping_sub(x0) as i32).wrapping_mul(2);
    let lines = if bytes > 0 { (y1.wrapping_sub(y0) as i32).max(0) } else { 0 };
    (0..lines as u32).map(move |r| (from.wrapping_add(r.wrapping_mul(from_pitch)), to.wrapping_add(r.wrapping_mul(to_pitch)), bytes as usize))
}

/// A coordinate in the screen's size: the game's conversion for each of its modes.
fn scaled(mode: u32, v: i32) -> i32 {
    match mode {
        0 => v >> 3,
        1 => ((v >> 2) + v) >> 3,
        2 => (v - (v >> 2)) >> 2,
        3 => v / 5,
        4 => v >> 2,
        5 => ((v >> 2) + v) >> 2,
        6 => ((v >> 1) + v) >> 2,
        7 => v.wrapping_mul(2) / 5,
        8 => (v / 2) - (v >> 4),
        9 => v >> 1,
        _ => v,
    }
}

/// The topmost corner's number and the lines the polygon covers.
#[derive(Clone, Copy, Default)]
struct Span {
    top: u32,
    min_y: i32,
    max_y: i32,
}

/// The corners of a record of `count` corners brought to the screen; None: nothing of it shows.
fn corners(m: &Memory, record: u32, count: u32) -> Option<Span> {
    let x = |k: u32| i32::from(m.rd16(record + 0x28 + 4 * k) as i16);
    let y = |k: u32| i32::from(m.rd16(record + 0x2a + 4 * k) as i16);
    let (mut min_x, mut max_x, mut min_y, mut max_y, mut top) = (x(0), x(0), y(0), y(0), 0);
    for k in 1..count {
        let (px, py) = (x(k), y(k));
        if px < min_x {
            min_x = px;
        } else if px > max_x {
            max_x = px;
        }
        if py < min_y {
            min_y = py;
            top = k;
        } else if py > max_y {
            max_y = py;
        }
    }
    if max_y < 0 || min_y >= 1920 || max_x < 0 || min_x >= 2560 {
        return None;
    }
    if count > 2 {
        if min_y >= max_y || min_x >= max_x {
            return None;
        }
        max_y = max_y.min(1920);
        if max_y - min_y >= 3999 || max_x - min_x >= 3999 {
            return None;
        }
    }
    let mode = m.rd32(RESOLUTION.at());
    if mode <= 9 {
        [min_x, max_x, min_y, max_y] = [min_x, max_x, min_y, max_y].map(|v| scaled(mode, v));
        if count >= 2 && (min_x >= max_x || min_y >= max_y) {
            return None;
        }
        for k in 0..count {
            for (at, v) in [(record + 0x28 + 4 * k, x(k)), (record + 0x2a + 4 * k, y(k))] {
                m.slice(at, 2).copy_from_slice(&(scaled(mode, v) as i16).to_le_bytes());
            }
        }
    }
    Some(Span { top, min_y, max_y })
}

/// A vertex colour's three bytes made one brightness: five times their sum and the middle one.
fn brightness(m: &Memory, at: u32) -> u8 {
    let [a, b, c] = [1, 2, 3].map(|k| u32::from(m.rd8(at + k)));
    ((5 * (a + b + c) + b) / 16) as u8
}

/// The shade table a record draws with, moved by the record's own brightness.
fn shade(m: &Memory, record: u32, by: u32) {
    m.wr32(record + 0x10, m.rd32(record + 0x10).wrapping_add(by));
}

/// What the walker does to a record before it is drawn.
fn prepare(m: &Memory, record: u32) {
    let t = m.rd8(record + 4);
    if t & 0x70 == 0x20 {
        shade(m, record, (u32::from(m.rd8(record + 0x18)) >> 2) << 9);
    }
    if m.rd8(FLATTEN.at()) == 0 || t & 7 >= 5 || t & 0x80 == 0 {
        return;
    }
    let t = m.rd8(record + 4);
    match t & 0x70 {
        0x30 => {
            let light = brightness(m, record + 0x18);
            m.wr8(record + 0x18, light);
            shade(m, record, (i32::from(light >> 2) - 0x20).wrapping_shl(9) as u32);
            m.wr8(record + 4, (t & 0xaf) | 0x20);
        }
        0x50 => {
            for k in 0..4 {
                let at = record + 0x18 + 4 * k;
                let light = brightness(m, at);
                m.wr8(at, light);
            }
            m.wr8(record + 4, (t & 0xcf) | 0x40);
            shade(m, record, 0xffff_c000);
        }
        _ => {}
    }
}

fn walk(c: &mut Cpu, list: u32) {
    let m = mem();
    let mut record = list;
    let mut span = Span::default();
    while record != 0 {
        let t = m.rd8(record + 4);
        if t != 0 {
            let kind = u32::from(t & 7);
            let shows = !(1..=4).contains(&kind) || corners(m, record, kind).map(|s| span = s).is_some();
            if shows {
                prepare(m, record);
                draw(c, m, record, span);
            }
        }
        record = m.rd32(record);
    }
}

fn draw(c: &mut Cpu, m: &Memory, record: u32, Span { top, min_y, max_y }: Span) {
    let t = m.rd8(record + 4);
    let kind = u32::from(t & 7);
    match kind {
        0 => guest_call(c, CONTROL.at(), &[record]),
        1 => guest_call(c, POINT.at(), &[record]),
        2 => guest_call(c, LINE.at(), &[record, top, min_y as u32, max_y as u32]),
        3 | 4 => {
            polygon(c, m, record, top, min_y, max_y, kind);
            0
        }
        5 | 6 if t & 0x80 != 0 => guest_call(c, SPRITE.at(), &[record]),
        5 | 6 => guest_call(c, BLOCK.at(), &[record]),
        _ => 0,
    };
}

/// The polygon drawer 0x40d3d0: the record's corners (the other way round when it faces away) as
/// vertices for the filler its type byte and the two after it choose.
fn polygon(c: &mut Cpu, m: &Memory, record: u32, top: u32, min_y: i32, max_y: i32, corners: u32) {
    let height = m.rd32(HEIGHT.at()) as i32;
    if min_y >= height {
        return;
    }
    let max_y = max_y.min(height);
    let x = |k: u32| i32::from(m.rd16(record + 0x28 + 4 * k) as i16);
    let y = |k: u32| i32::from(m.rd16(record + 0x2a + 4 * k) as i16);
    if corners == 4 {
        let at = |k: u32| y(top.wrapping_add(k) & 3);
        // (a quad whose corner two before the top is above both neighbours: two triangles)
        if at(2) < at(3) && at(2) < at(1) {
            return split(c, m, record);
        }
    }
    m.wr32(TEXTURE.at(), m.rd32(record + 0x14));
    m.wr32(COLOURS.at(), m.rd32(record + 0x10));
    let line = m.rd32(SCREEN.at()).wrapping_add((min_y.max(0) as u32).wrapping_mul(m.rd32(PITCH.at())));
    // the sign of the corners' turn, as the FPU leaves it: of a flat turn it can be minus
    // nothing (a level or upright pair times a negative), which counts as facing away
    let by = |a: i32, b: i32| f64::from(a) * f64::from(b);
    let away = (by(x(0) - x(1), y(2) - y(1)) - by(y(0) - y(1), x(2) - x(1))).is_sign_negative();
    let scale = f32::from_bits(m.rd32(UV_SCALE.at()));
    for k in 0..corners {
        let from = if away { corners - 1 - k } else { k };
        let vertex = VERTICES.at() + 32 * k;
        m.wr32(vertex, x(from) as u32);
        m.wr32(vertex + 4, y(from) as u32);
        for channel in 0..4 {
            let light = u16::from(m.rd8(record + 0x18 + 4 * from + channel)).clamp(7, 248);
            m.slice(vertex + 0x10 + 2 * channel, 2).copy_from_slice(&light.to_le_bytes());
        }
        for (place, byte) in [(0x18, 8), (0x1c, 9)] {
            let coordinate = f32::from(m.rd8(record + byte + 2 * from)) * scale;
            m.wr32(vertex + place, coordinate.to_bits());
        }
    }

    let (t, page, mix) = (m.rd8(record + 4), m.rd8(record + 5), m.rd8(record + 6));
    let args = [record, top, min_y as u32, max_y as u32, corners, line];
    // (the triangle types are drawn here, in Rust, with no call into the game)
    let types = |kind: usize| {
        count(kind);
        sw_raster::fill(m, kind, corners, VERTICES.at());
    };
    let other = |c: &mut Cpu, filler: usize, at: Us| {
        count(filler);
        guest_call(c, at.at(), &args);
    };
    if t & 0x80 == 0 {
        match (t & 8 != 0 && mix != 1, t & 0x70) {
            (true, 0x50) => types(usize::from(mix != 2)),
            (true, _) => other(c, 15, FILL_A),
            (false, 0x50) => other(c, 16, FILL_B),
            (false, _) => other(c, 17, FILL_C),
        }
        return;
    }
    let lines = |c: &mut Cpu, drawer: u32| {
        count(19);
        let [record, top, min_y, max_y, corners, line] = args;
        guest_call(c, FILL_LINES.at(), &[record, top, min_y, max_y, corners, line, Us(drawer).at()]);
    };
    let wide = m.rd8(FORMAT_565.at()) != 0;
    if page == 3 {
        return lines(c, if wide { 0x40dda0 } else { 0x40da10 });
    }
    if page != 7 {
        return;
    }
    let shape = t & 0x70;
    let mixed = t & 8 != 0;
    match shape {
        0x00..=0x20 => types(match (mixed, mix) {
            (false, _) => 2,
            (true, 2) => 4,
            (true, 3) => 5,
            (true, _) => 3,
        }),
        0x40 => types(match (mixed, mix) {
            (false, _) => 8,
            (true, 2) => 10,
            (true, 3) => 11,
            (true, _) => 9,
        }),
        0x50 if mixed && mix != 1 => {
            if mix == 2 { types(13) } else { other(c, 18, FILL_D) }
        }
        _ if mixed && mix != 1 => {
            // one light for the polygon: the record's second to fourth byte of its first colour
            for channel in 0..3 {
                let light = u16::from(m.rd8(record + 0x19 + channel).min(127) >> 2);
                m.slice(VERTICES.at() + 0x12 + 2 * channel, 2).copy_from_slice(&light.to_le_bytes());
            }
            types(if mix == 2 { 6 } else { 7 });
        }
        0x50 => types(12),
        _ => lines(c, match (shape == 0x30, wide) {
            (true, true) => 0x40e460,
            (true, false) => 0x40e2f0,
            (false, true) => 0x40e210,
            (false, false) => 0x40e130,
        }),
    }
}

/// The quad split 0x4101d0: corners 0, 1, 3 and then 3, 1, 2, each drawn as a triangle with the
/// record's corners and coordinates moved there for it (the colours stay).
fn split(c: &mut Cpu, m: &Memory, record: u32) {
    count(20);
    let half = |at: u32| {
        let bytes = m.slice(record + at, 2);
        [bytes[0], bytes[1]]
    };
    let put = |at: u32, v: [u8; 2]| m.slice(record + at, 2).copy_from_slice(&v);
    let (third, third_uv) = (m.rd32(record + 0x30), half(0x0c));
    m.wr32(record + 0x30, m.rd32(record + 0x34));
    put(0x0c, half(0x0e));
    split_half(c, m, record);
    m.wr32(record + 0x30, third);
    put(0x0c, third_uv);
    let (first, first_uv) = (m.rd32(record + 0x28), half(0x08));
    m.wr32(record + 0x28, m.rd32(record + 0x34));
    put(0x08, half(0x0e));
    split_half(c, m, record);
    m.wr32(record + 0x28, first);
    put(0x08, first_uv);
}

/// 0x410230: the record's first three corners, left out when nothing of them shows.
fn split_half(c: &mut Cpu, m: &Memory, record: u32) {
    let x = |k: u32| i32::from(m.rd16(record + 0x28 + 4 * k) as i16);
    let y = |k: u32| i32::from(m.rd16(record + 0x2a + 4 * k) as i16);
    let (mut min_x, mut max_x, mut min_y, mut max_y, mut top) = (x(0), x(0), y(0), y(0), 0);
    for k in 1..3 {
        min_x = min_x.min(x(k));
        max_x = max_x.max(x(k));
        if y(k) < min_y {
            min_y = y(k);
            top = k;
        }
        max_y = max_y.max(y(k));
    }
    let (width, height) = (m.rd32(WIDTH.at()) as i32, m.rd32(HEIGHT.at()) as i32);
    if max_y < 0 || min_y >= max_y || max_x < 0 || max_x <= min_x || min_x >= width || min_y >= height {
        return;
    }
    polygon(c, m, record, top, min_y, max_y.min(height), 3);
}

/// The list's records.
fn records(m: &Memory, list: u32) -> Vec<u32> {
    std::iter::successors(Some(list).filter(|&r| r != 0), |&r| Some(m.rd32(r)).filter(|&n| n != 0)).collect()
}

/// The screen and the list's records as they are.
fn snapshot(m: &Memory, screen: &[u8], all: &[u32]) -> (Vec<u8>, Vec<u8>) {
    (screen.to_vec(), all.iter().flat_map(|&r| m.slice(r, RECORD).to_vec()).collect())
}

fn put_back(m: &Memory, screen: &mut [u8], all: &[u32], saved: &(Vec<u8>, Vec<u8>)) {
    screen.copy_from_slice(&saved.0);
    for (&r, record) in all.iter().zip(saved.1.chunks_exact(RECORD)) {
        m.slice(r, RECORD).copy_from_slice(record);
    }
}

/// The textured polygons of a page given other type bytes, a different pair each time, so that
/// each of the polygon drawer's ways is compared, not only those the scene happens to take.
fn vary(m: &Memory, all: &[u32]) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    for &r in all {
        let t = m.rd8(r + 4);
        if !matches!(t & 7, 3 | 4) || t & 0x80 == 0 || m.rd8(r + 5) != 7 {
            continue;
        }
        let turn = TURN.fetch_add(1, Ordering::Relaxed);
        let shape = (turn % 8) as u8 * 0x10;
        let mixed = if turn / 8 % 2 == 1 { 8 } else { 0 };
        m.wr8(r + 4, (t & 0x87) | shape | mixed);
        m.wr8(r + 6, 1 + (turn / 16 % 3) as u8);
    }
}

/// Ours and the game's walk of one list, over the same screen and records: compared; the game's
/// stay.
fn both(c: &mut Cpu, list: u32, varied: bool) {
    let m = mem();
    let screen = m.slice(m.rd32(SCREEN.at()), (m.rd32(PITCH.at()) * m.rd32(HEIGHT.at())) as usize);
    let all = records(m, list);
    let before = snapshot(m, screen, &all);
    let registers = c.r;
    walk(c, list);
    let ours = snapshot(m, screen, &all);
    put_back(m, screen, &all, &before);
    c.r = registers;
    // (the game's whole way down, its polygons too; its walker keeps its place in the list where
    // its argument was, so that is set again)
    m.wr32(c.r[ESP] + 4, list);
    sw_raster::ORIGINALS.store(true, Ordering::Relaxed);
    call_original(c, WALKER.at());
    sw_raster::ORIGINALS.store(false, Ordering::Relaxed);
    let theirs = snapshot(m, screen, &all);
    if theirs != ours && COUNTS[1].fetch_add(1, Ordering::Relaxed) < 8 {
        let pixels = theirs.0.chunks(2).zip(ours.0.chunks(2)).filter(|(a, b)| a != b).count();
        let record = theirs.1.chunks(RECORD).zip(ours.1.chunks(RECORD)).position(|(a, b)| a != b);
        // the records whose box has the first differing pixel
        let at = theirs.0.chunks(2).zip(ours.0.chunks(2)).position(|(a, b)| a != b).unwrap_or(0);
        let pitch = m.rd32(PITCH.at()) as usize;
        let (px, py) = ((at * 2 % pitch / 2) as i16, (at * 2 / pitch) as i16);
        let over: Vec<String> = all.iter().filter(|&&r| matches!(m.rd8(r + 4) & 7, 1..=4)).filter_map(|&r| {
            let n = u32::from(m.rd8(r + 4) & 7);
            let xs: Vec<i16> = (0..n).map(|k| m.rd16(r + 0x28 + 4 * k) as i16).collect();
            let ys: Vec<i16> = (0..n).map(|k| m.rd16(r + 0x2a + 4 * k) as i16).collect();
            let inside = xs.iter().min() <= Some(&px) && xs.iter().max() >= Some(&px) && ys.iter().min() <= Some(&py) && ys.iter().max() >= Some(&py);
            inside.then(|| format!("{:02x}/{}/{}", m.rd8(r + 4), m.rd8(r + 5), m.rd8(r + 6)))
        }).collect();
        log!("sw: walk varied={varied}: {pixels} pixels differ, first at ({px}, {py}), record bytes {record:?}; over it {}", over.join(" "));
    }
}

/// Compare mode: the frame with its textured polygons varied, all put back, then the frame as it
/// is.
fn compare(c: &mut Cpu) {
    let m = mem();
    let list = m.rd32(c.r[ESP] + 4);
    let screen = m.slice(m.rd32(SCREEN.at()), (m.rd32(PITCH.at()) * m.rd32(HEIGHT.at())) as usize);
    let all = records(m, list);
    let before = snapshot(m, screen, &all);
    let registers = c.r;
    vary(m, &all);
    both(c, list, true);
    put_back(m, screen, &all, &before);
    c.r = registers;
    both(c, list, false);
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
}
