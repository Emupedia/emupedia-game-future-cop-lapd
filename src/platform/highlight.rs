//! A soft light on what a press of Action would work on (`wasm/docs/superpowers/specs/
//! 2026-12-27-interaction-highlight-design.md`). The game asks for a fresh press (robot data
//! +0x40 == 0, kept by 0x4465c0) in a few places; this module watches them, never changing what
//! they do. Positions are the game's 20.12 (x, y up, z), 4096 a turn for angles.

use super::light::Setting;
use super::{guest_call, mem};
use crate::rt::{Cpu, ESP, call_original};
use crate::ver::Us;
use std::cell::{Cell, RefCell};

/// The handlers (message, thing, other actor, ...) of claimable turrets, touch triggers and
/// moving mechanisms; a lift's update (thing, dt); the script boxes' touch test (box, actor).
pub const CLAIM_HANDLER: Us = Us(0x41bc60);
pub const TRIGGER_HANDLER: Us = Us(0x41f4c0);
pub const MECHANISM_HANDLER: Us = Us(0x41ebb0);
pub const LIFT_UPDATE: Us = Us(0x430500);
pub const BOX_TOUCH: Us = Us(0x420150);
/// (mode, value, actor, needs a press): whether the actor is what a trigger waits for
const FILTER: Us = Us(0x41e5e0);
const PLAYERS: Us = Us(0x511fd0);
const NET_PLAYER: Us = Us(0x511fa0);
const GAME_TIME: Us = Us(0x511ee4);
const ACTOR_COUNT: Us = Us(0x50e420);
const ACTORS: Us = Us(0x50e428);
/// the terrain pass's window: first column and row (bytes, per view) and its 25 entries
const WINDOW: Us = Us(0x4a3b00);
const ENTRIES: Us = Us(0x50dc80);
/// the display list's end (records are appended there)
const LIST_END: Us = Us(0x511dc0);
/// the handlers' message for a touch
const TOUCH: u32 = 10;
/// Ticks (1/300 s) a sighting holds: the game's frames are 8 apart.
const FRESH: u32 = 12;
/// How far from a box or trigger (beyond its sides) what shows it may stand: 1.5 units.
const PROP_REACH: i32 = 0x1800;

static SETTING: Setting = Setting::with_default("HighlightInteractables", "FCOP_HIGHLIGHT", true);

pub fn enabled() -> bool {
    SETTING.get()
}

/// The Preferences box: saved, and used from the next picture on.
pub fn set_enabled(on: bool) {
    SETTING.set(on);
}

/// What is lit: an actor's model, or the floor under a box or trigger with nothing to show it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Actor(u32),
    Floor { centre: [i32; 3], half: [i32; 3] },
}

thread_local! {
    /// what a press would work on, and the game time it was last seen so
    static LIT: RefCell<Vec<(What, u32)>> = const { RefCell::new(Vec::new()) };
    /// the display list records of the lit things in the picture being drawn
    static DRAWN: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    /// how many such ranges the last picture had (the browser's check)
    static LAST_DRAWN: Cell<u32> = const { Cell::new(0) };
    /// the terrain block being drawn (x, z), for the floor tiles
    static BLOCK: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// The guest function's n-th argument (from 1), at its entry.
fn arg(c: &Cpu, n: u32) -> u32 {
    mem().rd32(c.r[ESP] + 4 * n)
}

/// This computer's players' robots (in a network game only its own).
fn players() -> impl Iterator<Item = u32> {
    let m = mem();
    let net = m.rd32(NET_PLAYER.at()) as i32;
    (0..2u32).filter(move |&i| net < 0 || i == net as u32 & 0xf).map(move |i| m.rd32(PLAYERS.at() + 4 * i)).filter(|&p| p != 0)
}

/// The player's robot `actor` is, or is a part of (kind 0x12).
fn player(actor: u32) -> Option<u32> {
    let m = mem();
    if actor == 0 {
        return None;
    }
    let who = if m.rd8(actor + 0x16) == 0x12 { m.rd32(actor + 0xb4) } else { actor };
    players().find(|&p| p == who)
}

fn words(a: u32) -> [i32; 3] {
    [0, 4, 8].map(|o| mem().rd32(a + o) as i32)
}

fn position(actor: u32) -> [i32; 3] {
    words(actor + 0x50)
}

fn has_model(actor: u32) -> bool {
    mem().rd32(actor + 0x28) != 0
}

/// Player `p`'s robot faces `at`.
fn faces(p: u32, at: [i32; 3]) -> bool {
    let from = position(p);
    facing((from[0], from[2]), mem().rd16(p + 0xb0) as i32, (at[0], at[2]))
}

fn light(what: What) {
    let now = mem().rd32(GAME_TIME.at());
    LIT.with_borrow_mut(|l| {
        l.retain(|&(w, t)| w != what && now.wrapping_sub(t) <= FRESH);
        l.push((what, now));
    });
}

/// The lift (kind 10), scenery object (11) or beacon (30) with a model at a spot, the nearest
/// to its centre.
fn prop_at(centre: [i32; 3], half: [i32; 3]) -> Option<u32> {
    #[cfg(all(target_arch = "wasm32", feature = "web-test"))]
    if BARE.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let m = mem();
    (0..m.rd32(ACTOR_COUNT.at()).min(4096))
        .map(|i| m.rd32(ACTORS.at() + 4 * i))
        .filter(|&a| a != 0 && m.rd32(a + 8) as i32 > 0 && matches!(m.rd8(a + 0x16), 10 | 11 | 30) && has_model(a))
        .filter_map(|a| {
            let at = position(a);
            let out = |k: usize| at[k].wrapping_sub(centre[k]).wrapping_abs().wrapping_sub(half[k]);
            (out(0).max(out(2)) <= PROP_REACH).then(|| (length(at[0].wrapping_sub(centre[0]), at[2].wrapping_sub(centre[2])), a))
        })
        .min()
        .map(|(_, a)| a)
}

/// A press by `p` works at a box or trigger: what stands there is lit, else its floor.
fn light_spot(p: u32, centre: [i32; 3], half: [i32; 3]) {
    match prop_at(centre, half) {
        Some(a) => {
            if faces(p, position(a)) {
                light(What::Actor(a));
            }
        }
        None => {
            if faces(p, centre) {
                light(What::Floor { centre, half });
            }
        }
    }
}

/// The game's own test of whether `actor` is what a trigger waits for (it changes nothing).
fn wanted(c: &mut Cpu, mode: u8, value: u16, actor: u32) -> bool {
    let regs = c.r;
    let found = guest_call(c, FILTER.at(), &[mode as u32, value as u32, actor, 0]);
    c.r = regs;
    found & 0xff != 0
}

/// Claimable turret (0x41c920's tests, without the press).
pub fn claim(c: &mut Cpu) {
    let (msg, thing, other) = (arg(c, 1), arg(c, 2), arg(c, 3));
    let m = mem();
    if msg == TOUCH
        && enabled()
        && m.rd8(thing + 0x16) == 36
        && m.rd8(thing + 0xfe) == 0
        && let Some(p) = player(other)
    {
        let team = m.rd8(other + 0x18);
        let (from, to) = (words(p + 0x5c), words(thing + 0x5c));
        let d = [0, 1, 2].map(|k| to[k].wrapping_sub(from[k]));
        if (team == m.rd8(thing + 0xf6) || team == m.rd8(thing + 0xf7))
            && claim_in_range(d, m.rd32(p + 0x68) as i32, m.rd16(thing + 0xfc) as i16)
            && faces(p, position(thing))
        {
            light(What::Actor(thing));
        }
    }
    call_original(c, CLAIM_HANDLER.at());
}

/// A trigger touched: a press is needed with flag 4 of +0xa0, unless it is off (0x10).
pub fn trigger(c: &mut Cpu) {
    let (msg, thing, other) = (arg(c, 1), arg(c, 2), arg(c, 3));
    let m = mem();
    if msg == TOUCH
        && enabled()
        && m.rd8(thing + 0xa0) & 0x14 == 4
        && let Some(p) = player(other)
        && wanted(c, m.rd8(thing + 0xa1), m.rd16(thing + 0xa2), other)
    {
        if has_model(thing) {
            if faces(p, position(thing)) {
                light(What::Actor(thing));
            }
        } else {
            light_spot(p, position(thing), [0; 3]);
        }
    }
    call_original(c, TRIGGER_HANDLER.at());
}

/// A moving mechanism touched: in state 2 (+0xbd) a press is needed.
pub fn mechanism(c: &mut Cpu) {
    let (msg, thing, other) = (arg(c, 1), arg(c, 2), arg(c, 3));
    let m = mem();
    if msg == TOUCH
        && enabled()
        && m.rd8(thing + 0xbd) == 2
        && let Some(p) = player(other)
        && wanted(c, m.rd8(thing + 0xbc), m.rd16(thing + 0xba), other)
        && faces(p, position(thing))
    {
        light(What::Actor(thing));
    }
    call_original(c, MECHANISM_HANDLER.at());
}

/// A lift's update: the robot standing on it (+0xc4) could move it with a press.
pub fn lift(c: &mut Cpu) {
    let thing = arg(c, 1);
    let m = mem();
    if enabled()
        && players().any(|p| m.rd32(p + 0xc4) == thing)
        && lift_takes_press(m.rd8(thing + 0xc6), m.rd16(thing + 0xc4) as i16, m.rd32(thing + 0xc0) as i32)
    {
        light(What::Actor(thing));
    }
    call_original(c, LIFT_UPDATE.at());
}

/// A script box tested against an actor: a player's robot needs a press with flag 4.
pub fn box_touch(c: &mut Cpu) {
    let (b, actor) = (arg(c, 1), arg(c, 2));
    let m = mem();
    if enabled()
        && m.rd8(b + 0x14) & 4 != 0
        && m.rd8(actor + 0x16) == 1
        && let Some(p) = player(actor)
    {
        let s = |o: u32| m.rd16(b + o) as i16 as i32;
        let (centre, half) = ([s(0) << 8, s(2) << 8, s(4) << 8], [s(0xc) << 4, s(0xe) << 4, s(0x10) << 4]);
        if box_touches(centre, half, position(actor), m.rd32(actor + 0x68) as i32) {
            light_spot(p, centre, half);
        }
    }
    call_original(c, BOX_TOUCH.at());
}

/// The terrain pass starts a block, `pos` the address of its first point (its entry + 8).
pub fn terrain_block(pos: u32) {
    let off = pos.wrapping_sub(ENTRIES.at() + 8);
    let block = (off < 4 * 0x1f4 && off % 0x1f4 % 0x14 == 0).then(|| {
        let (view, k) = (off / 0x1f4, (off % 0x1f4 / 0x14) as i32);
        let first = |n: u32| mem().rd8(WINDOW.at() + 2 * view + n) as i8 as i32;
        (first(1) + k / 5, first(0) + k % 5)
    });
    BLOCK.set(block);
}

/// The block's floor tile `cell` was made record `r`: lit when a lit area is over it.
pub fn floor_tile(cell: u32, r: u32) {
    let Some(block) = BLOCK.get() else { return };
    if any_lit(|w| matches!(w, What::Floor { centre, half } if tile_under(block, cell, centre, half))) {
        DRAWN.with_borrow_mut(|d| d.push((r, r + 0x38)));
    }
}

/// Some lit thing passes `test` (none with the setting off).
fn any_lit(test: impl Fn(What) -> bool) -> bool {
    LIT.with_borrow(|l| {
        !l.is_empty() && enabled() && {
            let now = mem().rd32(GAME_TIME.at());
            l.iter().any(|&(w, t)| now.wrapping_sub(t) <= FRESH && test(w))
        }
    })
}

/// The lit things now (none with the setting off).
#[cfg(all(target_arch = "wasm32", feature = "web-test"))]
fn lit() -> Vec<What> {
    if !enabled() {
        return Vec::new();
    }
    let now = mem().rd32(GAME_TIME.at());
    LIT.with_borrow(|l| l.iter().filter(|x| now.wrapping_sub(x.1) <= FRESH).map(|x| x.0).collect())
}

/// Actor `a`'s model is drawn by `record`: its own, or a turret's other parts (+0x100, +0x104).
fn draws(a: u32, record: u32) -> bool {
    let m = mem();
    record == a + 0x28 || m.rd8(a + 0x16) == 36 && [0x100, 0x104].iter().any(|&o| matches!(m.rd32(a + o), part if part != 0 && record == part + 0x28))
}

/// model_draw 0x4280a0(record, ...), drawn by `anim::model_draw`: a lit thing's records noted.
pub fn model_draw(c: &mut Cpu) {
    let record = arg(c, 1);
    let shown = any_lit(|w| matches!(w, What::Actor(a) if draws(a, record)));
    let from = mem().rd32(LIST_END.at());
    super::anim::model_draw(c);
    let to = mem().rd32(LIST_END.at());
    if shown && to > from {
        DRAWN.with_borrow_mut(|d| d.push((from, to)));
    }
}

/// The picture being drawn has lit records.
pub fn any_drawn() -> bool {
    DRAWN.with_borrow(|d| !d.is_empty())
}

/// Display list record `r` belongs to a lit thing.
pub fn covers(r: u32) -> bool {
    DRAWN.with_borrow(|d| d.iter().any(|&(from, to)| (from..to).contains(&r)))
}

/// The picture is drawn: its records are made anew.
pub fn forget_drawn() {
    DRAWN.with_borrow_mut(|d| {
        LAST_DRAWN.set(d.len() as u32);
        d.clear();
    });
}

/// The light's strength now, slowly up and down (1.2 s of game time).
pub fn pulse() -> f32 {
    let t = (mem().rd32(GAME_TIME.at()) % 360) as f32 / 360.0;
    0.75 + 0.25 * (t * std::f32::consts::TAU).sin()
}

/// For `wasm/test/highlight.mjs`: the robot, every thing in the mission a press can work on,
/// what is lit, and how many record ranges the last picture lit, as JSON.
#[cfg(all(target_arch = "wasm32", feature = "web-test"))]
pub fn report() -> String {
    let m = mem();
    let list = |v: [i32; 3]| format!("[{},{},{}]", v[0], v[1], v[2]);
    let mut things = Vec::new();
    for i in 0..m.rd32(ACTOR_COUNT.at()).min(4096) {
        let a = m.rd32(ACTORS.at() + 4 * i);
        if a == 0 || m.rd32(a + 8) as i32 <= 0 {
            continue;
        }
        let kind = m.rd8(a + 0x16);
        let name = match kind {
            36 => "turret",
            10 => "lift",
            14 | 38 if m.rd8(a + 0xa0) & 0x14 == 4 => "trigger",
            32 => "mechanism",
            _ => continue,
        };
        let note = match kind {
            10 => format!("{}/{}/{}", m.rd8(a + 0xc6), m.rd16(a + 0xc4) as i16, m.rd32(a + 0xc0) as i32),
            36 => format!("{}/{}/{}", m.rd8(a + 0xfe), m.rd8(a + 0xf6), m.rd8(a + 0xf7)),
            _ => String::new(),
        };
        things.push(format!(r#"{{"what":"{name}","at":{},"note":"{note}"}}"#, list(position(a))));
    }
    let mut b = m.rd32(Us(0x4a05ac).at());
    for _ in 0..512 {
        if b == 0 {
            break;
        }
        let s = |o: u32| m.rd16(b + o) as i16 as i32;
        if m.rd8(b + 0x14) & 4 != 0 && m.rd8(b + 0x14) & 0x10 == 0 {
            let note = format!("{}/{}", m.rd8(b + 0x14), prop_at([s(0) << 8, s(2) << 8, s(4) << 8], [s(0xc) << 4, s(0xe) << 4, s(0x10) << 4]).is_some());
            things.push(format!(r#"{{"what":"box","at":{},"note":"{note}"}}"#, list([s(0) << 8, s(2) << 8, s(4) << 8])));
        }
        b = m.rd32(b + 0x24);
    }
    let lit: Vec<String> = lit()
        .iter()
        .map(|w| match *w {
            What::Actor(a) => format!(r#"{{"actor":{},"at":{}}}"#, m.rd8(a + 0x16), list(position(a))),
            What::Floor { centre, .. } => format!(r#"{{"floor":true,"at":{}}}"#, list(centre)),
        })
        .collect();
    let robot = players().next().map_or("null".into(), |p| format!("[{},{},{},{}]", position(p)[0], position(p)[1], position(p)[2], m.rd16(p + 0xb0)));
    format!(r#"{{"robot":{robot},"things":[{}],"lit":[{}],"drawn":{}}}"#, things.join(","), lit.join(","), LAST_DRAWN.get())
}

/// For the browser's check of the floor's light: spots taken to have nothing standing at them
/// (the game puts a beacon, a lift or a prop at nearly all).
#[cfg(all(target_arch = "wasm32", feature = "web-test"))]
pub static BARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For the browser's check: player 1's robot and its upper part (+0xdc) made whole again, so
/// standing about under fire does not end in a respawn.
#[cfg(all(target_arch = "wasm32", feature = "web-test"))]
pub fn heal() {
    let m = mem();
    if let Some(p) = players().next() {
        for a in [p, m.rd32(p + 0xdc)] {
            if a != 0 {
                m.wr16(a + 0x1c, m.rd16(a + 0x1e));
            }
        }
    }
}

/// For the browser's check: player 1's robot put at a place, turned to `yaw`, at rest.
#[cfg(all(target_arch = "wasm32", feature = "web-test"))]
pub fn place(x: i32, y: i32, z: i32, yaw: u16) {
    let m = mem();
    if let Some(p) = players().next() {
        for (o, v) in [(0x50, x), (0x54, y), (0x58, z)] {
            m.wr32(p + o, v as u32);
        }
        m.wr16(p + 0xb0, yaw);
        let data = m.rd32(p + 0xac);
        for o in [0x15c, 0x160, 0x164] {
            m.wr32(data + o, 0);
        }
    }
}

/// Closer than this (one unit) a thing is under or over the robot: it needs no facing.
const ON_TOP: f64 = 4096.0;

/// Within 60 degrees either side of the robot's heading, or right over the thing.
pub fn facing(from: (i32, i32), yaw: i32, to: (i32, i32)) -> bool {
    let (x, z) = (to.0 as f64 - from.0 as f64, to.1 as f64 - from.1 as f64);
    let far = x.hypot(z);
    // the robot faces (sin, 0, cos) of its yaw
    let (s, c) = (yaw as f64 * std::f64::consts::TAU / 4096.0).sin_cos();
    far <= ON_TOP || x * s + z * c >= 0.5 * far
}

/// The game's own length of (a, b) (0x41c9c0 ... 0x41ca0f, an octagon's approximation).
pub fn length(a: i32, b: i32) -> i32 {
    let (a, b) = (a.wrapping_abs(), b.wrapping_abs());
    let (short, long) = (a.min(b), a.max(b));
    let (rest, base) = if short <= long >> 1 {
        (short, long)
    } else {
        (long - short, long.wrapping_mul(75).wrapping_add(short.wrapping_mul(106)) >> 7)
    };
    ((rest >> 2) - (rest >> 6)).wrapping_add(base)
}

/// The claim's range test (0x41c920): `d` from the turret to the robot, the robot's radius and
/// the turret's range (+0xfc).
pub fn claim_in_range(d: [i32; 3], radius: i32, range: i16) -> bool {
    let limit = radius.wrapping_add((range as i32 + 0x400) << 4);
    length(length(d[0], d[2]), d[1]) < limit
}

/// The script box's touch test (0x420150): overlapping on every axis.
pub fn box_touches(centre: [i32; 3], half: [i32; 3], pos: [i32; 3], radius: i32) -> bool {
    (0..3).all(|k| centre[k].wrapping_sub(pos[k]).wrapping_abs().wrapping_sub(half[k]).wrapping_sub(radius) < 0)
}

/// Whether a press would move a lift the robot stands on (0x430500): its flags (+0xc6), its
/// pause after a move (+0xc4) and its wait at the floor (+0xc0).
pub fn lift_takes_press(flags: u8, pause: i16, wait: i32) -> bool {
    if flags & 2 != 0 || pause > 0 {
        return false;
    }
    if flags & 5 != 0 {
        wait >= 0 && flags & 4 == 0
    } else {
        wait == 0
    }
}

/// Whether floor tile `cell` (16 x + z) of terrain block (bx, bz) lies under the area: blocks
/// are 32 units, tiles 2 (as the game's height lookup 0x4545d0 finds them).
pub fn tile_under(block: (i32, i32), cell: u32, centre: [i32; 3], half: [i32; 3]) -> bool {
    const TILE: i32 = 0x2000;
    let from = [block.0 * 16 * TILE + (cell >> 4) as i32 * TILE, block.1 * 16 * TILE + (cell & 15) as i32 * TILE];
    [(from[0], 0), (from[1], 2)].iter().all(|&(at, k)| centre[k] - half[k] < at + TILE && centre[k] + half[k] >= at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: i32 = 4096;

    fn at(degrees: f64, far: i32) -> (i32, i32) {
        let a = degrees.to_radians();
        ((a.sin() * far as f64) as i32, (a.cos() * far as f64) as i32)
    }

    #[test]
    fn facing_is_a_cone_of_60_degrees_either_side_of_the_heading() {
        // yaw 0 faces +z
        for (deg, seen) in [(0.0, true), (50.0, true), (-50.0, true), (70.0, false), (-70.0, false), (90.0, false), (180.0, false)] {
            assert_eq!(facing((0, 0), 0, at(deg, 3 * U)), seen, "{deg} degrees");
        }
        // a quarter turn faces +x
        assert!(facing((0, 0), 1024, (3 * U, 0)));
        assert!(!facing((0, 0), 1024, (0, 3 * U)));
        // from somewhere else than the origin
        assert!(facing((10 * U, 10 * U), 2048, (10 * U, 7 * U)));
    }

    #[test]
    fn facing_right_over_the_thing_counts_whichever_way() {
        assert!(facing((0, 0), 0, (0, -U / 2)));
        assert!(facing((0, 0), 0, (0, 0)));
        assert!(!facing((0, 0), 0, (0, -2 * U)));
    }

    #[test]
    fn length_is_the_games_approximation() {
        assert_eq!(length(0, 0), 0);
        assert_eq!(length(4096, 0), 4096);
        // the shorter side at most half the longer: longer + shorter/4 - shorter/64
        assert_eq!(length(1000, 4000), 4235);
        assert_eq!(length(-4000, 1000), 4235);
        // else (75 long + 106 short)/128, and a quarter of the difference less a 64th of it
        assert_eq!(length(3000, 4000), 5063);
        assert_eq!(length(4000, -3000), 5063);
    }

    #[test]
    fn a_claim_reaches_the_radius_and_the_range_and_1024() {
        // (range + 1024) * 16 + radius
        assert!(claim_in_range([16383, 0, 0], 0, 0));
        assert!(!claim_in_range([16384, 0, 0], 0, 0));
        assert!(claim_in_range([0, 0, 16484], 100 + 1, 0));
        assert!(claim_in_range([17983, 0, 0], 0, 100));
        // the height counts too
        assert!(!claim_in_range([12000, 12000, 0], 0, 0));
    }

    #[test]
    fn a_box_is_touched_when_all_three_axes_overlap() {
        let (c, h) = ([0, 0, 0], [100, 200, 300]);
        assert!(box_touches(c, h, [149, 249, 349], 50));
        assert!(!box_touches(c, h, [150, 0, 0], 50));
        assert!(!box_touches(c, h, [0, 250, 0], 50));
        assert!(!box_touches(c, h, [0, 0, -350], 50));
        assert!(box_touches([1000, 0, 0], h, [900, 0, 0], 50));
    }

    #[test]
    fn the_floor_tiles_under_an_area_are_the_ones_it_overlaps() {
        let t = 0x2000; // a tile
        // a small area in the middle of block (1, 2)'s tile x 3, z 5
        let centre = [(16 + 3) * t + t / 2, 0, (32 + 5) * t + t / 2];
        let small = [1000, 0, 1000];
        assert!(tile_under((1, 2), 3 * 16 + 5, centre, small));
        assert!(!tile_under((1, 2), 3 * 16 + 6, centre, small));
        assert!(!tile_under((1, 2), 4 * 16 + 5, centre, small));
        assert!(!tile_under((2, 1), 3 * 16 + 5, centre, small), "x and z swapped");
        // on the corner of four tiles: all four
        let corner = [(16 + 3) * t, 0, (32 + 5) * t];
        for (x, z) in [(2, 4), (2, 5), (3, 4), (3, 5)] {
            assert!(tile_under((1, 2), x * 16 + z, corner, small), "tile {x} {z}");
        }
        // no size at all still picks the tile it is in
        assert!(tile_under((1, 2), 3 * 16 + 5, centre, [0; 3]));
    }

    #[test]
    fn a_lift_takes_a_press_only_at_rest_and_when_pressing_runs_it() {
        // no flags: moves by itself while waiting, takes a press when it has no wait
        assert!(lift_takes_press(0, 0, 0));
        assert!(!lift_takes_press(0, 0, 300));
        assert!(!lift_takes_press(0, 0, -1), "moving");
        // flag 1: pressed to move; flag 4: never by a press
        assert!(lift_takes_press(1, 0, 1));
        assert!(!lift_takes_press(1, 0, -1), "moving");
        assert!(!lift_takes_press(4, 0, 1));
        assert!(!lift_takes_press(5, 0, 1));
        // switched off (flag 2), or pausing after a move
        assert!(!lift_takes_press(2, 0, 0));
        assert!(!lift_takes_press(1, 5, 1));
    }
}
