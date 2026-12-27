//! `FCOP_STATS=1` (on with `FCOP_SAMPLE=1` too): frames a second and frame times, drawn by us
//! in the corner of the window chosen in Preferences, so no overlay tool (RivaTuner) has to hook
//! into our GL.
//! Counted are the new pictures shown (`picture`: Glide's and 2D frames), not the window's
//! repaints. The text is the last half second's: frames a second and the mean frame time,
//! then the longest and the 99th percentile frame time of the last second. The graph goes by
//! time, as RivaTuner's: one column per 1/60 s, 4 s across, a range of 0 to 20 ms, or 50, 100,
//! 200, 500, 1000 ms when a column shown is longer (labelled in its corner). A line as
//! RivaTuner's: each column the mean frame time of the frames ending in it and the two
//! columns before (50 ms), joined to the previous column; a frame longer than a column is a plateau over the columns it lies within
//! (a hitch stays as tall as it was). Yellow above 8.3 ms (under 120 fps), red above 16.7 ms (under 60 fps).
//! Redrawn 60 times a second; not in FCOP_SHOT's pictures.
use super::advapi32;
use super::dialog::draw::glyph;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use crate::host::time::Instant;
use std::time::Duration;

/// The choices of the drop-down in Preferences, in the order of the value kept: off, or the
/// corner the display is in.
pub const CHOICES: [&str; 5] = ["Off", "Top Left", "Top Right", "Bottom Left", "Bottom Right"];

/// REG_DWORD `ShowFps`: 0 off (default), 1...4 the corners as in `CHOICES` (1, top left, is
/// where the check box there was before had it); `FCOP_STATS=0...4` over it. u32::MAX: not read
/// yet.
static PLACE: AtomicU32 = AtomicU32::new(u32::MAX);

/// The value from what is set: the environment's over the registry's.
fn place_from(env: Option<&str>, stored: Option<u32>) -> u32 {
    let v = match env {
        Some(text) => text.parse().unwrap_or(1),
        None => stored.unwrap_or(0),
    };
    if v < CHOICES.len() as u32 { v } else { 1 }
}

/// 0 off, else the corner (`CHOICES`).
pub fn place() -> u32 {
    let v = PLACE.load(Ordering::Relaxed);
    if v != u32::MAX {
        return v;
    }
    let env = std::env::var("FCOP_STATS").ok();
    let stored = advapi32::value("", "ShowFps").and_then(|(_, d)| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?)));
    let v = place_from(env.as_deref(), stored);
    PLACE.store(v, Ordering::Relaxed);
    v
}

pub fn on() -> bool {
    static SAMPLE: OnceLock<bool> = OnceLock::new();
    place() != 0 || *SAMPLE.get_or_init(|| std::env::var_os("FCOP_SAMPLE").is_some_and(|v| v != "0"))
}

/// Where a picture of size `picture` goes in a window of size `window`: its top left pixel, 8
/// pixels from both edges of the chosen corner (top left when only `FCOP_SAMPLE` shows it).
pub fn origin(place: u32, window: (u32, u32), picture: (u32, u32)) -> (u32, u32) {
    let far = |window: u32, picture: u32| window.saturating_sub(picture + 8);
    let x = if matches!(place, 2 | 4) { far(window.0, picture.0) } else { 8 };
    let y = if matches!(place, 3 | 4) { far(window.1, picture.1) } else { 8 };
    (x, y)
}

/// Preferences' OK: saved, and shown there (or not) from the next picture on, counting afresh.
pub fn set_place(place: u32) {
    PLACE.store(place, Ordering::Relaxed);
    advapi32::set_value("", "ShowFps", 4, &place.to_le_bytes());
    let s = &mut *STATS.lock().unwrap();
    s.start = None;
    s.last = None;
    s.times.clear();
    s.total = 0.0;
    s.cols.clear();
    s.col = 0;
    s.text = [String::new(), String::new()];
    s.text_at = None;
    s.drawn = None;
}

/// Columns of the graph, one pixel each: the picture's width.
pub const W: usize = 240;
const COL_MS: f32 = 1000.0 / 60.0;
/// The graph's range at least: 0 to 20 ms.
const TOP_MS: f32 = 20.0;
const LINE: usize = 10;
const GRAPH: usize = 48;
/// The picture's height: two lines of text, a gap, the graph.
pub const H: usize = 2 * LINE + 2 + GRAPH;

struct Stats {
    start: Option<Instant>,
    last: Option<Instant>,
    /// frame times in ms of the last second, oldest first, and their sum
    times: VecDeque<f32>,
    total: f32,
    /// the graph's columns, oldest first; `col`: the number of columns made so far
    cols: VecDeque<Col>,
    col: u64,
    text: [String; 2],
    text_at: Option<Instant>,
    drawn: Option<Instant>,
}

/// A column of the graph: the frames ending in it (sum of their times, count), and the
/// longest frame it lies within.
#[derive(Clone, Copy, Default)]
struct Col {
    sum: f32,
    n: u32,
    long: f32,
}

static STATS: Mutex<Stats> = Mutex::new(Stats {
    start: None,
    last: None,
    times: VecDeque::new(),
    total: 0.0,
    cols: VecDeque::new(),
    col: 0,
    text: [String::new(), String::new()],
    text_at: None,
    drawn: None,
});

/// A new picture is shown now.
pub fn picture() {
    if !on() {
        return;
    }
    let s = &mut *STATS.lock().unwrap();
    let now = Instant::now();
    let start = *s.start.get_or_insert(now);
    let col_of = |t: Instant| ((t - start).as_secs_f32() * 1000.0 / COL_MS) as u64;
    let c = col_of(now);
    while s.col <= c {
        s.cols.push_back(Col::default());
        s.col += 1;
        if s.cols.len() > W {
            s.cols.pop_front();
        }
    }
    let Some(t) = s.last.replace(now) else { return };
    let ms = (now - t).as_secs_f32() * 1000.0;
    s.times.push_back(ms);
    s.total += ms;
    while s.total - s.times[0] >= 1000.0 {
        s.total -= s.times.pop_front().unwrap();
    }
    // the column it ends in, and every column before it lasted
    let n = s.cols.len() as u64;
    let last = s.cols.back_mut().unwrap();
    last.sum += ms;
    last.n += 1;
    for k in col_of(t).max(s.col - n)..s.col - 1 {
        let i = (n - (s.col - k)) as usize;
        s.cols[i].long = s.cols[i].long.max(ms);
    }
}

/// The display's new pixels (ARGB words, W x H) when they are due.
pub fn pixels() -> Option<Vec<u32>> {
    let s = &mut *STATS.lock().unwrap();
    let now = Instant::now();
    if s.drawn.is_some_and(|d| now - d < Duration::from_millis(16)) {
        return None;
    }
    s.drawn = Some(now);
    if s.text_at.is_none_or(|d| now - d >= Duration::from_millis(500)) {
        s.text_at = Some(now);
        text_of(s);
    }
    Some(render(s))
}

/// The text: frames a second and mean over the last half second, longest and 99th percentile
/// over the last second.
fn text_of(s: &mut Stats) {
    let (mut sum, mut n) = (0.0, 0);
    for &t in s.times.iter().rev() {
        if sum >= 500.0 {
            break;
        }
        sum += t;
        n += 1;
    }
    if n == 0 {
        return;
    }
    let mut second: Vec<f32> = s.times.iter().copied().collect();
    second.sort_unstable_by(f32::total_cmp);
    let max = second[second.len() - 1];
    let p99 = second[((second.len() - 1) as f32 * 0.99).round() as usize];
    s.text[0] = format!("{:.0} fps  {:.2} ms", n as f32 * 1000.0 / sum, sum / n as f32);
    s.text[1] = format!("max {max:.2}  99% {p99:.2} ms");
}

fn render(s: &Stats) -> Vec<u32> {
    let mut px = vec![0xa000_0000u32; W * H];
    text(&mut px, 2, 1, &s.text[0], 0xffff_ffff);
    text(&mut px, 2, 1 + LINE, &s.text[1], 0xffc0_c0c0);
    let cols: Vec<Col> = s.cols.iter().copied().collect();
    let skip = W - cols.len();
    // per column the mean of the frames ending in it and the two columns before (50 ms), or,
    // taller, the frame it lies within
    let ts: Vec<f32> = (0..cols.len())
        .map(|x| {
            let (sum, n) = cols[x.saturating_sub(2)..=x].iter().fold((0.0, 0), |(s, n), c| (s + c.sum, n + c.n));
            if n == 0 { cols[x].long } else { (sum / n as f32).max(cols[x].long) }
        })
        .collect();
    let top = top_ms(ts.iter().copied().fold(0.0, f32::max));
    let label = format!("{top:.0} ms");
    text(&mut px, W - 2 - text_width(&label), H - GRAPH, &label, 0xff80_8080);
    let y_of = |t: f32| H - 1 - ((t / top).min(1.0) * (GRAPH - 1) as f32).round() as usize;
    let mut prev: Option<f32> = None;
    for (x, &t) in ts.iter().enumerate() {
        if t == 0.0 {
            prev = None;
            continue;
        }
        // joined to the previous column
        let (lo, hi) = prev.map_or((t, t), |p| (t.min(p), t.max(p)));
        prev = Some(t);
        for y in y_of(hi)..=y_of(lo) {
            let t = (H - 1 - y) as f32 / (GRAPH - 1) as f32 * top;
            px[y * W + x + skip] = if t > 1000.0 / 60.0 {
                0xffff_5050
            } else if t > 1000.0 / 120.0 {
                0xffff_e050
            } else {
                0xff60_ff60
            };
        }
    }
    px
}

/// The graph's range for the longest column shown: 20 ms, or the first step above it (low
/// frame rates filled the whole graph red).
fn top_ms(max: f32) -> f32 {
    [TOP_MS, 50.0, 100.0, 200.0, 500.0].into_iter().find(|&t| max <= t).unwrap_or(1000.0)
}

fn text_width(s: &str) -> usize {
    s.chars().map(|ch| glyph(ch).map_or(3, |(_, _, w)| w as usize + 1)).sum()
}

fn text(px: &mut [u32], x: usize, y: usize, s: &str, c: u32) {
    let mut x = x as i32;
    for ch in s.chars() {
        let Some((g, l, w)) = glyph(ch) else {
            x += 3;
            continue;
        };
        for (row, bits) in g.iter().enumerate() {
            for col in l..l + w {
                let px_x = x + col - l;
                if bits >> col & 1 != 0 && (0..W as i32).contains(&px_x) {
                    px[(y + row) * W + px_x as usize] = c;
                }
            }
        }
        x += w + 1;
    }
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_values() {
        // nothing saved: off; the old check box's "on" (1) stays where it showed, top left
        assert_eq!(place_from(None, None), 0);
        assert_eq!(place_from(None, Some(1)), 1);
        assert_eq!(place_from(None, Some(4)), 4);
        assert_eq!(place_from(None, Some(9)), 1);
        // FCOP_STATS over what is saved
        assert_eq!(place_from(Some("3"), Some(1)), 3);
        assert_eq!(place_from(Some("0"), Some(2)), 0);
        assert_eq!(place_from(Some("yes"), None), 1);
    }

    #[test]
    fn corners() {
        // a 240 x 70 picture in a 1280 x 960 window, 8 pixels in from the corner's two edges
        assert_eq!(origin(1, (1280, 960), (240, 70)), (8, 8));
        assert_eq!(origin(2, (1280, 960), (240, 70)), (1032, 8));
        assert_eq!(origin(3, (1280, 960), (240, 70)), (8, 882));
        assert_eq!(origin(4, (1280, 960), (240, 70)), (1032, 882));
        // shown for FCOP_SAMPLE alone: top left
        assert_eq!(origin(0, (1280, 960), (240, 70)), (8, 8));
        // a window smaller than the picture: not off the top or left
        assert_eq!(origin(4, (100, 50), (240, 70)), (0, 0));
    }
}
