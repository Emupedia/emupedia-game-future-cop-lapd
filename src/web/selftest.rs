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
    static NEVER: Signal = Signal::new();
    static HELD: Mutex<()> = Mutex::new(());
    let timed_out = NEVER.wait(&HELD, lock(&HELD), Some(Instant::now() + Duration::from_millis(5))).1;
    format!(
        "turns {}; woke {}; timed out {}; spin ended {}; spoiled {}",
        lock(&TURNS).join(" "),
        lock(&WOKE).join(" "),
        if timed_out { "yes" } else { "no" },
        if SPUN.load(Ordering::Relaxed) == 1 { "yes" } else { "no" },
        SPOILED.load(Ordering::Relaxed),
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
