//! For `wasm/test`: what the page's scheduler must get right, run as the first thread.

use crate::host::sync::Signal;
use crate::host::thread;
use crate::host::time::Instant;
use std::hint::black_box;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

static TURN: Mutex<u32> = Mutex::new(0);
static CHANGED: Signal = Signal::new();
static TURNS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WOKE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static FLAG: AtomicU32 = AtomicU32::new(0);
static SPINNING: AtomicU32 = AtomicU32::new(0);
static SPUN: AtomicU32 = AtomicU32::new(0);
static SPOILED: AtomicU32 = AtomicU32::new(0);
static FRESH: AtomicU32 = AtomicU32::new(0);

/// Three turns each for two threads, each keeping 64 KB on its in-memory stack across the waits.
fn player(name: char, me: u32) {
    let mine = me as u8 + 1;
    let mut keep = [mine; 1 << 16];
    black_box(&mut keep);
    for round in 1..=3 {
        let mut turn = lock(&TURN);
        while *turn % 2 != me {
            turn = CHANGED.wait(&TURN, turn, None).0;
        }
        SPOILED.fetch_add(black_box(&keep).iter().filter(|&&b| b != mine).count() as u32, Ordering::Relaxed);
        lock(&TURNS).push(format!("{name}{round}"));
        *turn += 1;
        CHANGED.notify_all();
    }
}

/// Spins at what a loop head does until another thread sets the flag.
fn spinner() {
    crate::platform::turn_take();
    SPINNING.store(1, Ordering::Relaxed);
    while FLAG.load(Ordering::Relaxed) == 0 {
        crate::rt::rt_yield(std::ptr::null_mut());
    }
    SPUN.store(1, Ordering::Relaxed);
    crate::platform::turn_give();
}

pub fn threads() -> String {
    crate::rt::set_yield(crate::platform::turn_yield);
    let started: Vec<thread::JoinHandle<()>> = vec![
        thread::spawn(|| player('a', 0)),
        thread::spawn(|| player('b', 1)),
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(20));
            lock(&WOKE).push("20".into());
        }),
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(10));
            lock(&WOKE).push("10".into());
        }),
        thread::spawn(spinner),
        thread::spawn(|| {
            while SPINNING.load(Ordering::Relaxed) == 0 {
                thread::yield_now();
            }
            thread::sleep(Duration::from_millis(2));
            FLAG.store(1, Ordering::Relaxed);
        }),
    ];
    for t in started {
        let _ = t.join();
    }
    // a thread that has not run yet starts with variables of its own, not those one that ended
    // left behind
    let ends = thread::spawn(|| crate::platform::set_last_error(5));
    let starts = thread::spawn(|| FRESH.store((crate::platform::LAST_ERROR.get() == 0) as u32, Ordering::Relaxed));
    let _ = ends.join();
    let _ = starts.join();
    static NEVER: Signal = Signal::new();
    static HELD: Mutex<()> = Mutex::new(());
    let timed_out = NEVER.wait(&HELD, lock(&HELD), Some(Instant::now() + Duration::from_millis(5))).1;
    format!(
        "turns {}; woke {}; timed out {}; spin ended {}; spoiled {}; fresh {}",
        lock(&TURNS).join(" "),
        lock(&WOKE).join(" "),
        if timed_out { "yes" } else { "no" },
        if SPUN.load(Ordering::Relaxed) == 1 { "yes" } else { "no" },
        SPOILED.load(Ordering::Relaxed),
        if FRESH.load(Ordering::Relaxed) == 1 { "yes" } else { "no" },
    )
}

static GUEST_MS: Mutex<f64> = Mutex::new(0.0);

/// A 20 ms sleep, during which the check hides the page: how far the guest's clock moved.
pub fn hidden() {
    let before = crate::platform::kernel32::guest_us();
    thread::sleep(Duration::from_millis(20));
    *lock(&GUEST_MS) = (crate::platform::kernel32::guest_us() - before) as f64 / 1000.0;
}

pub fn guest_ms() -> f64 {
    *lock(&GUEST_MS)
}

/// Reading and writing what a made-up file list has (`wasm/test/files.mjs`).
pub fn files() -> String {
    use crate::host::fs;
    use std::path::Path;
    let root = Path::new("/data/FCopLAPD");
    let yes = |b: bool| if b { "yes" } else { "no" };
    // (the game's paths differ in case from the CD's)
    let read = fs::read_to_string(root.join("missions/m2c")).unwrap_or_else(|e| e.to_string());
    let listed: Vec<String> = fs::read_dir(root.join("MISSIONS"))
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let missing = fs::exists(&root.join("nope")) || fs::File::open(root.join("nope")).is_ok();
    // (the game opens each movie only to see it is there: nothing is downloaded until read)
    let unread = fs::File::open(root.join("missions/m3a")).and_then(|mut f| std::io::Seek::seek(&mut f, std::io::SeekFrom::End(0)));
    let gone = fs::read(root.join("Missions/GONE")).is_ok();
    let written = fs::write(root.join("registry.txt"), "a=1").is_ok()
        && fs::read_to_string(root.join("REGISTRY.TXT")).is_ok_and(|t| t == "a=1")
        && fs::is_file(&root.join("registry.txt"))
        && fs::is_dir(&root.join("Missions"));
    // what is written is kept for the next visit: a renamed file under its new name, part of one
    // written over as a whole, a removed one not, one only opened to write not
    let autosave = root.join("autosave.cfg");
    let _ = fs::write(root.join("autosave.tmp"), [1, 2, 3]).and_then(|()| fs::rename(root.join("autosave.tmp"), &autosave));
    let _ = fs::OpenOptions::new().write(true).open(&autosave).and_then(|mut f| std::io::Write::write_all(&mut f, &[9]));
    let _ = fs::write(root.join("gone.txt"), "x").and_then(|()| fs::remove_file(root.join("gone.txt")));
    let _ = fs::OpenOptions::new().write(true).open(root.join("missions/m3a"));
    let unread = unread.map_or_else(|e| e.to_string(), |n| n.to_string());
    format!("read {read}; listed {}; unread {unread}; missing {}; gone {}; written back {}", listed.join(" "), yes(missing), yes(gone), yes(written))
}

/// The next visit: what `files` wrote, read back (`wasm/test/files.mjs`).
pub fn kept() -> String {
    use crate::host::fs;
    use std::path::Path;
    let root = Path::new("/data/FCopLAPD");
    let registry = fs::read_to_string(root.join("REGISTRY.txt")).unwrap_or_else(|e| e.to_string());
    let autosave: Vec<String> = fs::read(root.join("autosave.cfg")).unwrap_or_default().iter().map(u8::to_string).collect();
    let gone = fs::exists(&root.join("gone.txt"));
    format!("registry {registry}; autosave {}; gone {}", autosave.join(" "), if gone { "yes" } else { "no" })
}
