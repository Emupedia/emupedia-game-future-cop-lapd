//! The software renderer's polygons in Rust: what the game calls to draw one (0x45b31f), with
//! everything under it: the clip test (0x45b5da), the fan (0x45b688), the triangle (0x45b6db,
//! gradients 0x45b7cc) and the P5 pixel loops of all fifteen triangle types. The game rewrote
//! its code to choose a type and hand it texture and colours; here they are read from where the
//! game keeps them. In the browser the translated original ran at ~200 ns a pixel.
//!
//! It draws exactly what the game draws, its quirks included: the FPU's 24-bit results (the
//! gradients truncated, the rest to nearest), edges walked from the top vertex, one pixel of
//! prestep (in all types but the plain textured one only where the rectangle cuts the line on
//! the left), carries that run from one packed value into the next, a shade that two types step
//! before they draw and two after, and the fan's copies of its first vertex. `FCOP_SW=0` runs
//! the game's code, `FCOP_SW=check` both and counts where the pixels differ (the browser's checks
//! switch it by `set_mode`).

use super::{guest_call, log, mem};
use crate::rt::{Cpu, ESP, Memory, call_original};
use crate::ver::Us;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The game's call to draw a polygon: (count, vertices), the type set before (0x45b294).
pub const POLYGON: Us = Us(0x45b31f);
const SET_TYPE: Us = Us(0x45b294);
const TYPE: Us = Us(0x48cd0c);
/// The texture and the colours of the polygon being drawn.
const TEXTURE: Us = Us(0x48cca4);
const COLOURS: Us = Us(0x48cca8);
/// Which way round the vertices go (0 or 1), and per top vertex and way the byte offsets of its
/// neighbours: the one the left edges go by, the one the right edges go by.
const WINDING: Us = Us(0x48ccf0);
const NEIGHBOURS: Us = Us(0x48ccf4);
/// The drawing's rectangle: left, top, right, bottom.
const CLIP: Us = Us(0x48c980);
const SCREEN: Us = Us(0x511dc4);
const PITCH: Us = Us(0x511f98);
/// The lit and coloured types' table: a 5-bit part of a colour at a 6-bit level.
const LIGHTING: Us = Us(0x48da20);
/// A vertex: x, y (i32), four channels (u16) at +0x10, u and v (f32) at +0x18.
const VERTEX: u32 = 32;

/// Where a type's colour comes from.
#[derive(Clone, Copy, PartialEq)]
enum Colour {
    /// red, green and blue across the triangle, no texture
    Gouraud,
    /// the texture; its colour 0 is see-through, here and in the next three
    Texture,
    /// the texture, lit by one light for the whole polygon
    Lit,
    /// the texture, a brightness across the triangle picking one of the palette's shades
    Shaded,
    /// the texture, lit by red, green and blue across the triangle
    Coloured,
    White,
}

/// What it does to the pixel there.
#[derive(Clone, Copy, PartialEq)]
enum Onto {
    Replace,
    /// colours with the top bit set are mixed half with it, others replace it
    Half,
    Add,
    Subtract,
}

/// The types by the game's numbers (its table of them: 0x48cd10).
const TYPES: [(Colour, Onto); 15] = [
    (Colour::Gouraud, Onto::Add),
    (Colour::Gouraud, Onto::Subtract),
    (Colour::Texture, Onto::Replace),
    (Colour::Texture, Onto::Half),
    (Colour::Texture, Onto::Add),
    (Colour::Texture, Onto::Subtract),
    (Colour::Lit, Onto::Add),
    (Colour::Lit, Onto::Subtract),
    (Colour::Shaded, Onto::Replace),
    (Colour::Shaded, Onto::Half),
    (Colour::Shaded, Onto::Add),
    (Colour::Shaded, Onto::Subtract),
    (Colour::Coloured, Onto::Replace),
    (Colour::Coloured, Onto::Add),
    (Colour::White, Onto::Replace),
];

pub const GAME: u32 = 0;
pub const RUST: u32 = 1;
pub const CHECK: u32 = 2;
/// (`sw_walk`: both on every frame)
pub const WALK_CHECK: u32 = 3;
static MODE: AtomicU32 = AtomicU32::new(u32::MAX);
/// The frame check's run of the game's own walk: its polygons are the game's too. (Apart from
/// the mode, which the page may set while that run is under way.)
pub static ORIGINALS: AtomicBool = AtomicBool::new(false);

pub fn mode() -> u32 {
    static FIRST: OnceLock<u32> = OnceLock::new();
    match MODE.load(Ordering::Relaxed) {
        u32::MAX => *FIRST.get_or_init(|| match std::env::var("FCOP_SW").as_deref() {
            Ok("0") => GAME,
            Ok("check") => CHECK,
            Ok("walk") => WALK_CHECK,
            _ => RUST,
        }),
        set => set,
    }
}

/// For the checks: 0 the game's code, 1 ours, 2 both compared polygon by polygon, 3 frame by
/// frame.
pub fn set_mode(mode: u32) {
    MODE.store(mode.min(WALK_CHECK), Ordering::Relaxed);
}

/// Compare mode's counts: polygons compared as the type the game drew them with, per type; then
/// as the type each had its turn with, per type; then those that differed, and those of no type
/// known here.
const COUNTED: usize = 2 * TYPES.len() + 2;
static COUNTS: [AtomicU32; COUNTED] = [const { AtomicU32::new(0) }; COUNTED];
const IN_TURN: usize = TYPES.len();
const DIFFERED: usize = 2 * TYPES.len();
const OTHERS: usize = 2 * TYPES.len() + 1;

pub fn counts() -> [u32; COUNTED] {
    std::array::from_fn(|k| COUNTS[k].load(Ordering::Relaxed))
}

/// The hook of 0x45b31f (cdecl: its caller takes the arguments off).
pub fn polygon(c: &mut Cpu) {
    let m = mem();
    let mode = mode();
    let kind = m.rd32(TYPE.at()) as usize;
    if mode == GAME || ORIGINALS.load(Ordering::Relaxed) || kind >= TYPES.len() {
        if mode == CHECK && kind >= TYPES.len() {
            COUNTS[OTHERS].fetch_add(1, Ordering::Relaxed);
        }
        return call_original(c, POLYGON.at());
    }
    let (count, vertices) = (m.rd32(c.r[ESP] + 4), m.rd32(c.r[ESP] + 8));
    if mode == CHECK {
        return compare(c, count, vertices, kind);
    }
    fill(m, kind, count, vertices);
    c.r[ESP] += 4;
}

/// What the drawing goes into.
struct Frame {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    pixels: u32,
    pitch: u32,
    winding: u32,
}

impl Frame {
    fn read(m: &Memory) -> Frame {
        let [left, top, right, bottom] = [0, 4, 8, 12].map(|k| m.rd32(CLIP.at() + k) as i32);
        Frame { left, top, right, bottom, pixels: m.rd32(SCREEN.at()), pitch: m.rd32(PITCH.at()), winding: m.rd32(WINDING.at()) }
    }
}

/// The vertices' smallest and largest x and y.
fn extent(m: &Memory, count: u32, vertices: u32) -> [(i32, i32); 2] {
    let point = |k: u32| (m.rd32(vertices + VERTEX * k) as i32, m.rd32(vertices + VERTEX * k + 4) as i32);
    let first = point(0);
    (1..count).map(point).fold([(first.0, first.0), (first.1, first.1)], |[x, y], p| [(x.0.min(p.0), x.1.max(p.0)), (y.0.min(p.1), y.1.max(p.1))])
}

/// The polygon of `count` vertices as type `kind`: a fan about the first vertex. The texture and
/// colours are the ones in the game's memory; the vertices are copied over, as the game does.
pub fn fill(m: &Memory, kind: usize, count: u32, vertices: u32) {
    let frame = Frame::read(m);
    // left out when outside the rectangle or without width or height (0x45b5da)
    let [(x0, x1), (y0, y1)] = extent(m, count, vertices);
    if x0 > frame.right || y0 > frame.bottom || x1 < frame.left || y1 < frame.top || x0 == x1 || y0 == y1 {
        return;
    }
    let (colour, onto) = TYPES[kind];
    let operands = Operands::new(m, colour, onto, vertices);
    let (mut at, mut left) = (vertices, count);
    loop {
        triangle(m, &frame, at, (colour, onto), &operands);
        if left <= 3 {
            return;
        }
        // (the next triangle: the first vertex copied over the one just done with)
        let first: [u32; 8] = std::array::from_fn(|k| m.rd32(at + 4 * k as u32));
        for (k, word) in first.into_iter().enumerate() {
            m.wr32(at + VERTEX + 4 * k as u32, word);
        }
        at += VERTEX;
        left -= 1;
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    x: i32,
    y: i32,
    /// the texture coordinates, 16.16 as floats
    u: f32,
    v: f32,
    /// brightness, red, green, blue
    channels: [u16; 4],
}

impl Vertex {
    fn read(m: &Memory, p: u32) -> Vertex {
        Vertex {
            x: m.rd32(p) as i32,
            y: m.rd32(p + 4) as i32,
            u: f32::from_bits(m.rd32(p + 0x18)),
            v: f32::from_bits(m.rd32(p + 0x1c)),
            channels: std::array::from_fn(|k| m.rd16(p + 0x10 + 2 * k as u32)),
        }
    }
}

/// The texture coordinates and channels: their values (16.16 and 8.8), or how they change per
/// pixel to the right or per line down an edge.
#[derive(Clone, Copy, Default)]
struct Values {
    u: i32,
    v: i32,
    channels: [i32; 4],
}

impl Values {
    fn add(&mut self, step: &Values) {
        self.u = self.u.wrapping_add(step.u);
        self.v = self.v.wrapping_add(step.v);
        for (value, step) in self.channels.iter_mut().zip(step.channels) {
            *value = value.wrapping_add(step);
        }
    }

    /// `step` taken `times` over, each product rounded as the FPU rounds it.
    fn advance(&mut self, step: &Values, times: f32) {
        // (the product is exact in a double, so it rounds once, as the FPU's does)
        let by = |x: i32| nearest((f64::from(x) * f64::from(times)) as f32);
        self.add(&Values { u: by(step.u), v: by(step.v), channels: step.channels.map(by) });
    }
}

/// A left edge: its height, where it starts and how x and the values change a line.
#[derive(Clone, Copy, Default)]
struct Left {
    height: i32,
    x: i32,
    dx: f32,
    start: Values,
    step: Values,
}

#[derive(Clone, Copy, Default)]
struct Right {
    height: i32,
    x: i32,
    dx: f32,
}

/// fistp of a result already rounded to the control word's precision, to nearest.
fn nearest(x: f32) -> i32 {
    let r = x.round_ties_even();
    if (-2147483648.0..2147483648.0).contains(&r) { r as i32 } else { i32::MIN }
}

/// x to 24 bits, toward zero: what the FPU keeps under the control word 0xc7f. `x` has to be
/// the exact result, or a double that no rounding took across a 24-bit number: differences and
/// products of numbers this small are exact, and 1 / area cannot come that close.
fn cut(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !0x1fff_ffff)
}

/// The changes per pixel to the right, truncated as the FPU computes them.
fn gradients(top: Vertex, left: Vertex, right: Vertex) -> Values {
    let int = |a: i32, b: i32| f64::from(a.wrapping_sub(b));
    let (right_x, left_y) = (int(right.x, top.x), int(left.y, top.y));
    let (left_x, right_y) = (int(left.x, top.x), int(right.y, top.y));
    let area = cut(cut(right_x * left_y) - cut(left_x * right_y));
    let inverse = cut(1.0 / area);
    let per_pixel = |t: f64, l: f64, r: f64, scale: f64| {
        let by_right = cut(r - t);
        let by_left = cut(l - t);
        let x = cut(cut(cut(by_right * left_y) - cut(by_left * right_y)) * scale).trunc();
        if (-2147483648.0..2147483648.0).contains(&x) { x as i32 } else { i32::MIN }
    };
    let coordinate = |t: f32, l: f32, r: f32| per_pixel(f64::from(t), f64::from(l), f64::from(r), inverse);
    // (the channels are read as signed words here, and made 256 times finer)
    let channel = |k: usize| {
        let of = |v: Vertex| f64::from(v.channels[k] as i16);
        per_pixel(of(top), of(left), of(right), inverse * 256.0)
    };
    Values { u: coordinate(top.u, left.u, right.u), v: coordinate(top.v, left.v, right.v), channels: std::array::from_fn(channel) }
}

/// The edges from the top vertex by `first` to `last` (one if the first of the two is level):
/// each pair with its height.
fn chain(top: Vertex, first: Vertex, last: Vertex) -> impl Iterator<Item = (Vertex, Vertex, i32)> {
    let height = first.y.wrapping_sub(top.y);
    let second = last.y.wrapping_sub(first.y);
    let a = (height != 0).then_some((top, first, height));
    let b = (second > 0).then_some((first, last, second));
    a.into_iter().chain(b)
}

fn left_edge(a: Vertex, b: Vertex, height: i32) -> Left {
    let each = 1.0 / height as f32;
    // (the channels change by the difference of their low bytes only)
    let change = |k: usize| nearest(((i32::from(b.channels[k] & 0xff) - i32::from(a.channels[k] & 0xff)) << 8) as f32 * each);
    Left {
        height,
        x: a.x,
        dx: b.x.wrapping_sub(a.x) as f32 * each,
        start: Values { u: nearest(a.u), v: nearest(a.v), channels: a.channels.map(|c| i32::from(c) << 8) },
        step: Values { u: nearest((b.u - a.u) * each), v: nearest((b.v - a.v) * each), channels: std::array::from_fn(change) },
    }
}

/// What a polygon's triangles draw with.
struct Operands<'a> {
    texture: &'a [u8],
    /// 16 bits each
    colours: u32,
    /// a lit type's table rows for the colour's three parts, the low one first
    rows: [&'a [u8]; 3],
}

impl<'a> Operands<'a> {
    fn new(m: &'a Memory, colour: Colour, onto: Onto, vertices: u32) -> Operands<'a> {
        let textured = !matches!(colour, Colour::Gouraud | Colour::White);
        // (one light for the polygon: its first vertex's blue, green and red, 5 bits of them
        // when adding, 6 when taking)
        let levels = if onto == Onto::Add { 0x1f } else { 0x3f };
        let row = |channel: u32| m.slice(LIGHTING.at() + 32 * u32::from(m.rd8(vertices + channel) & levels), 32);
        Operands {
            texture: if textured { m.slice(m.rd32(TEXTURE.at()), 0x1_0000) } else { &[] },
            colours: m.rd32(COLOURS.at()),
            rows: if colour == Colour::Lit { [row(0x16), row(0x14), row(0x12)] } else { [&[], &[], &[]] },
        }
    }
}

/// The triangle at `vertices` (three of them).
fn triangle(m: &Memory, frame: &Frame, vertices: u32, (colour, onto): (Colour, Onto), o: &Operands) {
    let three: [Vertex; 3] = std::array::from_fn(|k| Vertex::read(m, vertices + VERTEX * k as u32));
    let y = [three[0].y, three[1].y, three[2].y];
    if y[0] == y[1] && y[0] == y[2] {
        return;
    }
    let top_index: u32 = if y[0] <= y[1] {
        if y[0] <= y[2] { 0 } else { 2 }
    } else if y[1] <= y[2] {
        1
    } else {
        2
    };
    let way = 2 * top_index + frame.winding;
    let at = |offset: u32| Vertex::read(m, vertices + offset);
    let left = at(u32::from(m.rd8(NEIGHBOURS.at() + way * 2)));
    let right = at(u32::from(m.rd8(NEIGHBOURS.at() + way * 2 + 1)));
    let top = at((way & !1) << 4);
    let across = gradients(top, left, right);

    // the edges, rounded to nearest
    let mut lefts = [Left { height: -1, ..Default::default() }; 3];
    for (slot, (a, b, height)) in lefts.iter_mut().zip(chain(top, left, right)) {
        *slot = left_edge(a, b, height);
    }
    let mut rights = [Right { height: -1, ..Default::default() }; 3];
    for (slot, (a, b, height)) in rights.iter_mut().zip(chain(top, right, left)) {
        *slot = Right { height, x: a.x, dx: b.x.wrapping_sub(a.x) as f32 / height as f32 };
    }

    let top_y = y[top_index as usize];
    if top_y >= frame.bottom {
        return;
    }
    let (mut l, mut r) = (0, 0);
    let (mut x_left, mut x_right) = (lefts[0].x as f32, rights[0].x as f32);
    let (mut left_rows, mut right_rows) = (lefts[0].height, rights[0].height);
    let mut values = lefts[0].start;
    let mut line = frame.pixels.wrapping_add((top_y as u32).wrapping_mul(frame.pitch));
    let mut row = top_y;
    let above = top_y.wrapping_sub(frame.top);
    if above < 0 {
        // the lines above the rectangle are stepped over at once
        let skip = -above;
        let mut rows = skip;
        right_rows = rights[0].height - rows;
        if right_rows <= 0 {
            rows -= rights[0].height;
            r = 1;
            x_right = rights[1].x as f32;
            right_rows = rights[1].height - rows;
            if right_rows <= 0 {
                return;
            }
        }
        x_right += rows as f32 * rights[r].dx;
        let mut rows = skip;
        left_rows = lefts[0].height - rows;
        if left_rows <= 0 {
            rows -= lefts[0].height;
            l = 1;
            x_left = lefts[1].x as f32;
            left_rows = lefts[1].height - rows;
            if left_rows <= 0 {
                return;
            }
        }
        x_left += rows as f32 * lefts[l].dx;
        values = lefts[l].start;
        values.advance(&lefts[l].step, rows as f32);
        line = frame.pixels;
        row = 0;
    }

    // (only the plain textured type steps to its first pixel everywhere)
    let always = colour == Colour::Texture && onto == Onto::Replace;
    loop {
        let (mut start, mut end) = (nearest(x_left), nearest(x_right));
        if end > frame.left {
            end = end.min(frame.right);
            let cut_off = start < frame.left;
            start = start.max(frame.left);
            let width = end.wrapping_sub(start);
            if width > 0 {
                let mut first = values;
                // (the game steps the values from the edge to one pixel past the start)
                if always || cut_off {
                    first.advance(&across, start.wrapping_add(1) as f32 - x_left);
                }
                let pixels = m.slice(line.wrapping_add((start as u32).wrapping_mul(2)), 2 * width as usize);
                span(m, (colour, onto), pixels, o, first, across);
            }
        }
        x_right += rights[r].dx;
        x_left += lefts[l].dx;
        values.add(&lefts[l].step);
        row += 1;
        if row >= frame.bottom {
            return;
        }
        line = line.wrapping_add(frame.pitch);
        left_rows -= 1;
        right_rows -= 1;
        if left_rows == 0 {
            if right_rows == 0 {
                return;
            }
            l += 1;
            x_left = lefts[l].x as f32;
            values = lefts[l].start;
            left_rows = lefts[l].height;
            if left_rows <= 0 {
                return;
            }
        } else if right_rows == 0 {
            r += 1;
            x_right = rights[r].x as f32;
            right_rows = rights[r].height;
            if right_rows <= 0 {
                return;
            }
        }
    }
}

/// A line of the triangle: its pixels from the values at the first and their change.
fn span(m: &Memory, kind: (Colour, Onto), pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    match kind {
        (Colour::Gouraud, Onto::Add) => gouraud::<true>(pixels, first, across),
        (Colour::Gouraud, _) => gouraud::<false>(pixels, first, across),
        (Colour::Texture, Onto::Replace) => cutout(m, pixels, o, first, across),
        (Colour::Texture, Onto::Half) => textured::<Half>(m, pixels, o, first, across),
        (Colour::Texture, Onto::Add) => textured::<Add>(m, pixels, o, first, across),
        (Colour::Texture, Onto::Subtract) => textured::<Subtract>(m, pixels, o, first, across),
        (Colour::Lit, Onto::Add) => lit::<true>(m, pixels, o, first, across),
        (Colour::Lit, _) => lit::<false>(m, pixels, o, first, across),
        (Colour::Shaded, Onto::Replace) => shaded::<Replace, false>(m, pixels, o, first, across),
        (Colour::Shaded, Onto::Half) => shaded::<Half, false>(m, pixels, o, first, across),
        (Colour::Shaded, Onto::Add) => shaded::<Add, true>(m, pixels, o, first, across),
        (Colour::Shaded, Onto::Subtract) => shaded::<Subtract, true>(m, pixels, o, first, across),
        (Colour::Coloured, Onto::Add) => coloured::<true>(m, pixels, o, first, across),
        (Colour::Coloured, _) => coloured::<false>(m, pixels, o, first, across),
        (Colour::White, _) => pixels.fill(0xff),
    }
}

/// A 555 colour's three parts, the low one first.
fn parts(colour: u16) -> [u32; 3] {
    let c = u32::from(colour);
    [c & 31, c >> 5 & 31, c >> 10 & 31]
}

fn join(parts: [u32; 3]) -> u16 {
    (parts[0] | parts[1] << 5 | parts[2] << 10) as u16
}

fn there(pixel: &[u8]) -> u16 {
    u16::from_le_bytes([pixel[0], pixel[1]])
}

fn set(pixel: &mut [u8], colour: u16) {
    pixel.copy_from_slice(&colour.to_le_bytes());
}

/// `more` added to the pixel, each part up to full.
fn added(pixel: &mut [u8], more: [u32; 3]) {
    let was = parts(there(pixel));
    set(pixel, join(std::array::from_fn(|k| (was[k] + more[k]).min(31))));
}

/// `less` taken from the pixel, each part down to nothing.
fn subtracted(pixel: &mut [u8], less: [u32; 3]) {
    let was = parts(there(pixel));
    set(pixel, join(std::array::from_fn(|k| was[k].saturating_sub(less[k]))));
}

/// How a colour goes onto the pixel there.
trait Mix {
    fn put(pixel: &mut [u8], colour: u16);
}
struct Replace;
struct Half;
struct Add;
struct Subtract;

impl Mix for Replace {
    fn put(pixel: &mut [u8], colour: u16) {
        set(pixel, colour);
    }
}

impl Mix for Half {
    fn put(pixel: &mut [u8], colour: u16) {
        if colour < 0x8000 {
            return set(pixel, colour);
        }
        // half of each: red with blue, and green by itself
        let was = there(pixel);
        let red_blue = (((colour & 0x7c1f) + (was & 0x7c1f)) & 0xf83e) >> 1;
        let green = (((colour & 0x3e0) + (was & 0x3e0)) >> 1) & 0x3e0;
        set(pixel, red_blue | green);
    }
}

impl Mix for Add {
    fn put(pixel: &mut [u8], colour: u16) {
        added(pixel, parts(colour));
    }
}

impl Mix for Subtract {
    fn put(pixel: &mut [u8], colour: u16) {
        subtracted(pixel, parts(colour));
    }
}

/// The plain textured type: u and v each in 16.16.
fn cutout(m: &Memory, pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    let (mut s, mut t) = (first.u as u32, first.v as u32);
    for pixel in pixels.chunks_exact_mut(2) {
        let texel = u32::from(o.texture[((t >> 8 & 0xff00) | (s >> 16 & 0xff)) as usize]);
        s = s.wrapping_add(across.u as u32);
        t = t.wrapping_add(across.v as u32);
        if texel != 0 {
            set(pixel, m.rd16(o.colours + 2 * texel));
        }
    }
}

/// The other textured types keep u and v in one word, 8.8 each: u's overflow runs into v's
/// fraction.
fn packed(at: Values) -> u32 {
    (at.u as u32 >> 8 & 0xffff) | ((at.v as u32) << 8 & 0xffff_0000)
}

fn packed_step(across: Values) -> u32 {
    (across.u as u32 >> 8 & 0xffff) | ((across.v as u32 & 0x00ff_ff00) << 8)
}

fn texel(o: &Operands, uv: u32) -> u32 {
    u32::from(o.texture[((uv >> 16 & 0xff00) | (uv >> 8 & 0xff)) as usize])
}

fn textured<M: Mix>(m: &Memory, pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    let (mut uv, step) = (packed(first), packed_step(across));
    for pixel in pixels.chunks_exact_mut(2) {
        let texel = texel(o, uv);
        uv = uv.wrapping_add(step);
        if texel != 0 {
            M::put(pixel, m.rd16(o.colours + 2 * texel));
        }
    }
}

fn lit<const ADD: bool>(m: &Memory, pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    let (mut uv, step) = (packed(first), packed_step(across));
    for pixel in pixels.chunks_exact_mut(2) {
        let texel = texel(o, uv);
        uv = uv.wrapping_add(step);
        if texel == 0 {
            continue;
        }
        let colour = parts(m.rd16(o.colours + 2 * texel));
        let light = std::array::from_fn(|k| u32::from(o.rows[k][colour[k] as usize]));
        if ADD { added(pixel, light) } else { subtracted(pixel, light) }
    }
}

/// The shade across a line in two parts: which of the palettes, and what is below that, at a
/// word's top.
struct Shade {
    palette: u8,
    rest: u32,
    palette_step: u8,
    rest_step: u32,
}

impl Shade {
    fn new(first: Values, across: Values) -> Shade {
        let (brightness, change) = (first.channels[0] as u32, across.channels[0] as u32);
        Shade { palette: (brightness >> 8) as u8 >> 2, rest: brightness << 22, palette_step: (change >> 10) as u8, rest_step: change << 22 }
    }

    fn step(&mut self) {
        let (rest, carry) = self.rest.overflowing_add(self.rest_step);
        self.rest = rest;
        self.palette = self.palette.wrapping_add(self.palette_step).wrapping_add(u8::from(carry));
    }
}

/// `EARLY`: the shade steps before a pixel is drawn, not after.
fn shaded<M: Mix, const EARLY: bool>(m: &Memory, pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    let (mut uv, step) = (packed(first), packed_step(across));
    let mut shade = Shade::new(first, across);
    for pixel in pixels.chunks_exact_mut(2) {
        let texel = texel(o, uv);
        uv = uv.wrapping_add(step);
        if EARLY {
            shade.step();
        }
        if texel != 0 {
            M::put(pixel, m.rd16(o.colours + 2 * (u32::from(shade.palette) << 8 | texel)));
        }
        if !EARLY {
            shade.step();
        }
    }
}

fn coloured<const ADD: bool>(m: &Memory, pixels: &mut [u8], o: &Operands, first: Values, across: Values) {
    let lighting = m.slice(LIGHTING.at(), 64 * 32);
    let (mut uv, step) = (packed(first), packed_step(across));
    let [_, red, green, blue] = first.channels.map(|c| c as u32);
    let [_, red_change, green_change, blue_change] = across.channels.map(|c| c as u32);
    // red and green share a word (red's carries run into green), blue has the top of its own
    let mut red_green = (red & 0xffff) | (green << 16);
    let red_green_step = (red_change & 0xffff) | (green_change << 16);
    let (mut blue, blue_step) = (blue << 16, blue_change << 16);
    for pixel in pixels.chunks_exact_mut(2) {
        let texel = texel(o, uv);
        if texel != 0 {
            let colour = parts(m.rd16(o.colours + 2 * texel));
            let levels = [blue >> 26, red_green >> 26, red_green >> 10 & 63];
            let light: [u8; 3] = std::array::from_fn(|k| lighting[(levels[k] << 5 | colour[k]) as usize]);
            if ADD {
                // (added in bytes, up to full)
                let was = parts(there(pixel));
                set(pixel, join(std::array::from_fn(|k| u32::from(light[k].wrapping_add(was[k] as u8).min(31)))));
            } else {
                set(pixel, join(light.map(|x| u32::from(x & 31))));
            }
        }
        uv = uv.wrapping_add(step);
        red_green = red_green.wrapping_add(red_green_step);
        blue = blue.wrapping_add(blue_step);
    }
}

fn gouraud<const ADD: bool>(pixels: &mut [u8], first: Values, across: Values) {
    let [_, red, green, blue] = first.channels.map(|c| c as u32);
    let [_, red_change, green_change, blue_change] = across.channels.map(|c| c as u32);
    // here blue and green share a word, and red has its own
    let mut blue_green = (blue & 0xffff) | (green << 16);
    let blue_green_step = (blue_change & 0xffff) | (green_change << 16);
    let (mut red, red_step) = (red << 16, red_change << 16);
    for pixel in pixels.chunks_exact_mut(2) {
        let levels = [blue_green >> 10 & 63, blue_green >> 26, red >> 26];
        if ADD { added(pixel, levels) } else { subtracted(pixel, levels) }
        blue_green = blue_green.wrapping_add(blue_green_step);
        red = red.wrapping_add(red_step);
    }
}

/// The polygon's box on the screen: where each of its lines starts, and their bytes.
fn polygon_box(m: &Memory, count: u32, vertices: u32) -> (Vec<u32>, usize) {
    let frame = Frame::read(m);
    let [(x0, x1), (y0, y1)] = extent(m, count, vertices);
    let (x0, x1) = (x0.saturating_sub(2).max(frame.left), x1.saturating_add(3).min(frame.right));
    let (y0, y1) = (y0.saturating_sub(2).max(frame.top), y1.saturating_add(3).min(frame.bottom));
    let lines = (y0..y1).map(|y| frame.pixels.wrapping_add((y as u32).wrapping_mul(frame.pitch)).wrapping_add(2 * x0 as u32)).collect();
    (lines, 2 * x1.saturating_sub(x0).max(0) as usize)
}

fn copy(m: &Memory, (lines, bytes): &(Vec<u32>, usize)) -> Vec<u8> {
    lines.iter().flat_map(|&at| m.slice(at, *bytes).to_vec()).collect()
}

fn paste(m: &Memory, (lines, bytes): &(Vec<u32>, usize), saved: &[u8]) {
    for (&at, was) in lines.iter().zip(saved.chunks_exact((*bytes).max(1))) {
        m.slice(at, *bytes).copy_from_slice(was);
    }
}

/// Ours and the game's polygon as type `kind` on the same pixels and vertices, compared; what
/// the game's call leaves stays.
fn both(c: &mut Cpu, count: u32, vertices: u32, kind: usize) {
    let m = mem();
    let area = polygon_box(m, count, vertices);
    let buffer = m.slice(vertices, (VERTEX * count) as usize);
    let (before, points) = (copy(m, &area), buffer.to_vec());
    fill(m, kind, count, vertices);
    let (drawn, ours) = (copy(m, &area), buffer.to_vec());
    paste(m, &area, &before);
    buffer.copy_from_slice(&points);
    call_original(c, POLYGON.at());
    let theirs = copy(m, &area);
    if (theirs != drawn || *buffer != ours[..]) && COUNTS[DIFFERED].fetch_add(1, Ordering::Relaxed) < 8 {
        let differing = theirs.chunks(2).zip(drawn.chunks(2)).filter(|(a, b)| a != b).count();
        log!("sw: type {kind}: {differing} pixels differ, extent {:?}", extent(m, count, vertices));
    }
}

/// Compare mode: the polygon as a type whose turn it is (so that each is compared, whatever
/// the game draws), all put back, then as its own, type `kind`.
fn compare(c: &mut Cpu, count: u32, vertices: u32, kind: usize) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    let m = mem();
    let turn = TURN.fetch_add(1, Ordering::Relaxed) as usize % TYPES.len();
    let registers = c.r;
    let area = polygon_box(m, count, vertices);
    let buffer = m.slice(vertices, (VERTEX * count) as usize);
    let (before, points) = (copy(m, &area), buffer.to_vec());
    // (the game's own code sets itself for a type)
    guest_call(c, SET_TYPE.at(), &[turn as u32]);
    c.r = registers;
    both(c, count, vertices, turn);
    COUNTS[IN_TURN + turn].fetch_add(1, Ordering::Relaxed);
    paste(m, &area, &before);
    buffer.copy_from_slice(&points);
    guest_call(c, SET_TYPE.at(), &[kind as u32]);
    c.r = registers;
    both(c, count, vertices, kind);
    COUNTS[kind].fetch_add(1, Ordering::Relaxed);
}
