# Browser Port, Plan 2: The Main Menu Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The game's main menu shows in Chrome from a local page, the mouse and keyboard work in it, and the game's data files are fetched as the game opens them.

**Architecture:** The native platform layer is compiled to wasm32 with wasm-bindgen, merged with the translated game module (`wasm-merge`), and reaches the browser through a new `host` module (clock, threads, files) that is plain `std` natively. Each guest thread is a WebAssembly stack paused by JSPI, with its own region for Rust's in-memory stack; a small scheduler written in Rust picks who runs.

**Tech Stack:** Rust `wasm32-unknown-unknown`, wasm-bindgen 0.2.129, web-sys, web-time, glow on WebGL2, binaryen `wasm-merge`, JSPI, Node 24 for the tests.

**Spec:** `wasm/docs/superpowers/specs/2026-12-25-browser-port-design.md` (step 2 of "Order of work")

## Global Constraints

- The native builds do not change: after every task `cargo test --release` and `cargo test --release --features translate` pass without warnings.
- Changes to existing files stay small and behind `cfg(target_arch = "wasm32")` (or a feature), so that upstream changes keep merging.
- Desktop Chrome and Edge 137+. No cross-origin isolation headers, no `SharedArrayBuffer`.
- `wasm-bindgen = "=0.2.129"`, the CLI the same version. `wasm-merge` from binaryen 133 or newer, found in the folder `BINARYEN` names, else on `PATH`.
- Nothing made from the EXE is committed: all output goes to `wasm/build/` (ignored). The EXE comes from `FCOP_EXE`; the game data from `FCOP_DATA`, a folder holding `FCopLAPD/` and `Video/`. Both are only read.
- Layout: guest base `0x0100_0000`, guest span `0x2000_0000`, main stack `0x80_0000`, game table base `0x1_0000`, runtime table base `0x2_0000`, a guest thread's in-memory stack 1 MB.
- No local paths, machine details or names of data repositories in committed files.
- Browser tests are headless and muted, open no window on the desktop, remove their profiles and temporary files, and stop only the processes they started.

## Review Focus

1. A browser without JSPI or WebGL2: the page says which is missing instead of failing in the console (Task 5).
2. A data folder that lacks a needed file: the page names it instead of hanging (Task 4).
3. A tab hidden for a while: the game stands still and goes on, its clocks do not jump (Task 3).
4. A later visit after a data file changed: the new one is fetched, not the kept copy (Task 4).
5. A resized window or a scaled display: the menu stays 4:3 and the mouse still hits its items (Task 5).

## Where things stand (measured while planning)

- `cargo check --lib --target wasm32-unknown-unknown`, with cranelift-jit/module/native and glutin left out, fails only in `platform/gl.rs`, `platform/window.rs` and `rt.rs` (18 errors).
- What compiles but fails when run there: `Instant::now`, `thread::spawn`, `thread::sleep`, a `Condvar` wait, `std::fs`; `eprintln!` prints nothing.
- A throwaway experiment (Node, JSPI): two stacks pausing inside Rust and game code corrupt each other's in-memory stack unless the stack pointer is switched by hand, and are clean when it is. `wasm-merge` resolves the game module's imports against the runtime's exports, the data words included. wasm-ld has `--table-base` but no `--initial-table`, and Rust links with `--stack-first`, so the guest base must lie above the main stack.
- Not tried: wasm-bindgen together with this. Task 1 settles it.
- Of the 38 functions that cannot nest, 10 have no unproven table; the rest mostly use two forms of range check (Task 6). The menu does not need them nested, so that task comes last.

## File Structure

| File | Holds |
|---|---|
| `src/rt/layout.rs` | the browser build's memory and table numbers |
| `src/host/mod.rs` | what the platform layer asks of its host: `time`, `thread`, `sync`, `fs`; `std` natively |
| `src/host/sched.rs`, `src/host/tree.rs` | the scheduler and the file list as plain logic, built and tested on every target |
| `src/host/web/` | their browser side (wasm32 only) |
| `src/web.rs` | the browser build's start: dispatch table, image, game (wasm32 only) |
| `src/platform/input.rs` | `Input`, `fit`, `overlay_span`, key codes: shared by both windows |
| `src/platform/window_web.rs` | the window on a canvas |
| `wasm/runtime/` | the cdylib crate wasm-bindgen reads (a workspace of its own, like `android/`) |
| `wasm/web/` | the page: `index.html`, `main.js`, `sched.js`, `files.js`, `page.js` |
| `wasm/build.mjs`, `wasm/tools/serve.mjs` | the build; the local server with the game data |
| `wasm/test/` | checks that need the built site |

---

### Task 1: The runtime builds for the browser and calls into the game's code

**Files:**
- Create: `src/rt/layout.rs`, `src/web.rs`, `src/platform/input.rs`, `src/platform/window_web.rs`, `wasm/runtime/Cargo.toml`, `wasm/runtime/.cargo/config.toml`, `wasm/runtime/src/lib.rs`, `wasm/web/sched.js`, `wasm/build.mjs`, `wasm/test/boot.mjs`
- Modify: `Cargo.toml`, `src/lib.rs`, `src/rt.rs`, `src/image.rs`, `src/platform/{mod.rs, gl.rs, window.rs, anim.rs}`, `src/translate/{mod.rs, module.rs}`, `src/bin/translate.rs`, `tests/common/translated.rs`, `tests/game.rs`, `wasm/tools/{check-module.mjs, depth.mjs}`
- Test: `tests/web_layout.rs`, `tests/translated.rs`, `wasm/test/boot.mjs`

**Interfaces:**
- Produces: `fcop::rt::layout::{GUEST_BASE, GUEST_SPAN, MAIN_STACK, GAME_TABLE_BASE, RUNTIME_TABLE_BASE: u32}`; `fcop::translate::slot_table(&Translated) -> Vec<u8>`; `Image::from_bytes(Vec<u8>) -> std::io::Result<Image>`; `fcop::web::install(slots: &[u8])`; `platform::load_game(img: &Image, game_dir: PathBuf) -> Cpu` (the part of `run_game` before the entry is run).

- [ ] **Step 1: Write the failing test** `tests/web_layout.rs`

```rust
//! The browser build's memory and table layout: one set of numbers, in the code and in the
//! linker's arguments.

use fcop::rt::layout::*;

#[test]
fn the_linker_gets_the_layout_the_code_uses() {
    let config = include_str!("../wasm/runtime/.cargo/config.toml");
    for arg in [format!("--global-base={}", GUEST_BASE + GUEST_SPAN), format!("--table-base={RUNTIME_TABLE_BASE}"), format!("stack-size={MAIN_STACK}")] {
        assert!(config.contains(&arg), "{arg} is missing");
    }
}

#[test]
fn the_parts_do_not_overlap() {
    assert_eq!(GUEST_BASE, 0x0100_0000);
    assert!(MAIN_STACK <= GUEST_BASE);
    assert!(GAME_TABLE_BASE < RUNTIME_TABLE_BASE);
}
```

and in `tests/translated.rs`:

```rust
#[test]
fn the_slot_table_lists_every_function_and_the_hooked_originals() {
    let t = translated(&[("a", store as Snippet), ("b", store as Snippet)], &[], &options()).unwrap();
    let w: Vec<u32> = slot_table(&t).chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(w[0], t.foreign_slot);
    assert_eq!(w[1] as usize, t.slots.len());
    for (k, (&address, &slot)) in t.slots.iter().enumerate() {
        assert_eq!(w[2 + 2 * k..4 + 2 * k], [address, slot]);
    }
    assert_eq!(w[2 + 2 * t.slots.len()] as usize, t.hooked.len());
}
```

- [ ] **Step 2: Run** `cargo test --release --features translate --test web_layout --test translated`. Expected: compile errors, `layout` and `slot_table` unknown.

- [ ] **Step 3: Implement** `rt::layout`, `slot_table` (little-endian `u32`s: `foreign`, `n`, `n` × (address, slot), `m`, `m` × (address, slot of the original), hooked in address order), and `translate` writing it as `slots.bin`. `Options::default()` takes `GUEST_BASE` and `GAME_TABLE_BASE`. The game module imports `env.__indirect_function_table` (was `env.table`): rename it in `module.rs` and in every consumer (`tests/common/translated.rs`, `tests/game.rs`, `wasm/tools/*.mjs`). In `translated.rs`: `BYTES = GUEST_BASE as usize + (32 << 20)`, the poll and countdown words at `BYTES - 16` and `BYTES - 12`. Write `wasm/runtime/.cargo/config.toml`:

```toml
[build]
target = "wasm32-unknown-unknown"

[target.wasm32-unknown-unknown]
rustflags = [
  "-C", "target-feature=+tail-call",
  "-C", "link-arg=--export-table",
  "-C", "link-arg=--export=__stack_pointer",
  "-C", "link-arg=--export=__heap_base",
  "-C", "link-arg=--export=rt_poll",
  "-C", "link-arg=--export=rt_countdown",
  "-C", "link-arg=--global-base=553648128",
  "-C", "link-arg=--table-base=131072",
  "-C", "link-arg=-z", "-C", "link-arg=stack-size=8388608",
]
```

- [ ] **Step 4: Run** the same command. Expected: PASS. Then `node wasm/tools/check-module.mjs` on a fresh translation: `ok`.

- [ ] **Step 5: Commit** `translate: the browser build's layout and the slot table`.

- [ ] **Step 6: Make the library compile for wasm32.** `Cargo.toml`: move `cranelift-jit`, `cranelift-module`, `cranelift-native`, `glutin`, `glutin-winit` under `cfg(not(target_arch = "wasm32"))`; add for wasm32 `wasm-bindgen = "=0.2.129"`, `js-sys`, `web-sys` (`console`, `HtmlCanvasElement`, `WebGl2RenderingContext`), `web-time = "1"`; add the feature `web-test = []`. Then:
  - `lib.rs`: `jit` and `start` not on wasm32; `web` only there.
  - `rt.rs` on wasm32: `GUEST_SPAN` is the layout's; `Memory`'s base is `GUEST_BASE as *mut u8`, `map` does nothing above the span (thunks, the return marker) and panics on a range that crosses it, `slice`/`rd*`/`wr*` assert the address is inside (with `web-test` or debug assertions); `Dispatch::enter` is a Rust function calling the table slot; `POLL` has `export_name = "rt_poll"` and a new `static mut` word `rt_countdown` stands beside it; every `rt_*` helper is `no_mangle`.
  - `anim.rs` on wasm32: `SCRATCH = GUEST_SPAN - SCRATCH_SIZE`; `platform/mod.rs` on wasm32: the heap arena ends there (`ARENA_HI`, 1 GB natively, would run into the runtime's memory).
  - `gl.rs`: the glutin parts not on wasm32; `GLSL` for wasm32 is `#version 300 es` with `highp` for float, int, sampler2D, sampler2DArray, sampler2DShadow; `compile` takes `noperspective` out as on Android.
  - `input.rs`: move `Input`, `fit`, `overlay_span` and `vk_of` out of `window.rs`, which re-exports them.
  - `window_web.rs` (`#[cfg_attr(target_arch = "wasm32", path = "window_web.rs")] pub mod window;`): every item of `window.rs` that other modules use, bodies `unimplemented!()` until Task 5.
  - `platform/mod.rs`: split `load_game` out of `run_game`; the `lift::FIXED_BASE` lines native only.
  Run `cargo check --lib --target wasm32-unknown-unknown`. Expected: no errors.

- [ ] **Step 7: Write the failing check** `wasm/test/boot.mjs`

```js
// node --experimental-wasm-jspi wasm/test/boot.mjs     (after: node wasm/build.mjs --test)
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const site = new URL('../build/site/', import.meta.url);
const glue = await import(new URL('fcop.js', site));
const ex = await glue.default({ module_or_path: await readFile(new URL('fcop_bg.wasm', site)) });
assert.equal(ex.__stack_pointer.value, 0x800000);
assert.equal(glue.smoke(), 2);                             // the game's own strchr("hello", 'l')
assert.equal(await WebAssembly.promising(ex.pause_probe)(), 7); // a pause and back
console.log('boot: ok');
```

- [ ] **Step 8: Implement the build.** `cargo install wasm-bindgen-cli --version 0.2.129 --locked`. `wasm/runtime`: cdylib `fcop-web` depending on `fcop` by path, its own `[workspace]`, the same `[patch.crates-io]` as the root, feature `web-test = ["fcop/web-test"]`; `src/lib.rs` embeds `include_bytes!(env!("FCOP_EXE"))` and `concat!(env!("FCOP_GAME_DIR"), "/slots.bin")`, and with `web-test` exports `smoke()` (install, `load_game`, call `Us(0x4780d0)` with a guest string, return result minus string) and the raw `pause_probe` that calls the raw import `#[link(wasm_import_module = "./sched.js")] fn suspend()`. `wasm/web/sched.js` for now: `export const suspend = new WebAssembly.Suspending(() => new Promise((r) => setTimeout(r, 0)));`. `wasm/build.mjs [--test]`: translate `FCOP_EXE` into `wasm/build/game`; `cargo build --release` in `wasm/runtime`; check `wasm-bindgen --version`; `wasm-bindgen --target web --out-name fcop --out-dir wasm/build/site`; `wasm-merge fcop_bg.wasm env ../game/game.wasm game --all-features` over `fcop_bg.wasm`; copy `wasm/web/*` into the site. `.gitignore` gains `/wasm/runtime/target/`.

- [ ] **Step 9: Run** `node wasm/build.mjs --test`, then `node --experimental-wasm-jspi wasm/test/boot.mjs`. Expected: `boot: ok`. If wasm-bindgen drops an export, renames the table or wraps the raw import: rule on the smallest fix (instantiate by hand in `main.js`, or load the two modules side by side) and record it.

- [ ] **Step 10: Commit** `browser: the runtime compiles for wasm32 and calls the translated game`.

---

### Task 2: Clock, messages and the end of the game

**Files:**
- Create: `src/host/mod.rs`, `src/host/web/mod.rs`, `wasm/web/page.js`
- Modify: `src/lib.rs`, `src/rt.rs`, `src/platform/*.rs` (every use of `Instant`/`SystemTime`), `src/platform/kernel32.rs` (`terminate`)
- Test: `tests/web_rules.rs`, `wasm/test/boot.mjs`

**Interfaces:**
- Produces: `fcop::host::time::{Instant, SystemTime, UNIX_EPOCH}`; `fcop::web::hook_panics()`; `host::web::exit(code: u32) -> !`; `page.js` exports `exited(code)`.

- [ ] **Step 1: Write the failing test** `tests/web_rules.rs`

```rust
//! What the browser does not have must be asked of `host`: an upstream change that uses `std`
//! for it on the browser's path would fail only when played.

use std::path::{Path, PathBuf};

/// Built for the desktop or Android only, or never reached in a browser.
const NATIVE_ONLY: [&str; 4] = ["window.rs", "sample.rs", "dualsense.rs", "android_pad.rs"];

fn files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
        }
    }
    let mut out = vec![PathBuf::from("src/rt.rs")];
    walk(Path::new("src/platform"), &mut out);
    out.retain(|p| !NATIVE_ONLY.iter().any(|n| p.ends_with(n)));
    out
}

fn forbid(what: &str, uses: impl Fn(&str) -> bool) {
    let mut found = Vec::new();
    for f in files() {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in text.lines().take_while(|l| !l.contains("#[cfg(test)]")).enumerate() {
            if !line.trim_start().starts_with("//") && uses(line) {
                found.push(format!("{}:{}: {}", f.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{what} must come from host:\n{}", found.join("\n"));
}

#[test]
fn the_clock_comes_from_host() {
    forbid("the clock", |l| l.contains("std::time") && (l.contains("Instant") || l.contains("SystemTime")));
}
```

- [ ] **Step 2: Run** `cargo test --release --test web_rules`. Expected: FAIL listing the uses in `platform/` and `rt.rs`.
- [ ] **Step 3: Implement** `host::time` (`std::time` natively, `web_time` on wasm32) and switch every listed use. In `lib.rs`, before the modules, for wasm32 a `macro_rules! eprintln` that sends the line to `console.log`, so no call site changes; `hook_panics` sends a panic's message and place to `console.error`; `kernel32::terminate` on wasm32 calls `page.js`'s `exited(code)` and never returns.
- [ ] **Step 4: Run** the test: PASS. Add to `boot.mjs`: a `web-test` export `selftest_clock()` returns the milliseconds two `Instant::now()` calls are apart around a 2 ms busy loop; `assert(glue.selftest_clock() >= 2)`, and `eprintln!` in it shows in Node's output. Run the build and `boot.mjs`: `boot: ok`.
- [ ] **Step 5: Commit** `browser: the clock, messages and exit through host`.

---

### Task 3: Guest threads pause and take turns

**Files:**
- Create: `src/host/sched.rs`, `src/host/web/thread.rs`, `wasm/test/threads.mjs`
- Modify: `src/host/mod.rs`, `src/rt.rs`, `src/platform/{mod.rs, kernel32.rs, misc.rs, dsound.rs, user32.rs, fps.rs, dshow.rs, dplay.rs}`, `wasm/web/sched.js`, `tests/web_rules.rs`
- Test: `tests/sched.rs`, `wasm/test/threads.mjs`

**Interfaces:**
- Consumes: `host::time::Instant`.
- Produces:

```rust
// host/sched.rs — plain logic, every target; times are milliseconds
pub type TaskId = u32;
pub type SignalId = u32;
#[derive(Debug, PartialEq)]
pub enum Next { Run(TaskId), SleepUntil(f64), Idle }
impl Scheduler {
    pub const fn new() -> Scheduler;
    pub fn add(&mut self) -> TaskId;                                   // ready
    pub fn yield_now(&mut self, t: TaskId);                            // ready again, at the back
    pub fn sleep(&mut self, t: TaskId, until: f64);
    pub fn wait(&mut self, t: TaskId, on: SignalId, until: Option<f64>);
    pub fn notify_all(&mut self, on: SignalId);
    pub fn finish(&mut self, t: TaskId);
    pub fn next(&mut self, now: f64) -> Next;                          // a Run takes it off the queue
    pub fn timed_out(&self, t: TaskId) -> bool;                        // how its last wait ended
}
// host::thread
pub fn spawn(f: impl FnOnce() + Send + 'static);                       // natively: 64 MB stack
pub fn sleep(d: Duration);
pub fn yield_now();
// host::sync
impl Signal {
    pub const fn new() -> Signal;
    pub fn wait<'a, T>(&self, m: &'a Mutex<T>, g: MutexGuard<'a, T>, until: Option<Instant>) -> (MutexGuard<'a, T>, bool);
    pub fn notify_all(&self);
}
// platform
pub struct ThreadState;  // take() and restore(self): thread id, TLS slots, held turn, last error
```

- [ ] **Step 1: Write the failing test** `tests/sched.rs`

```rust
use fcop::host::sched::{Next, Scheduler};

#[test]
fn ready_tasks_run_in_the_order_they_became_ready() {
    let mut s = Scheduler::new();
    let (a, b) = (s.add(), s.add());
    assert_eq!(s.next(0.0), Next::Run(a));
    s.yield_now(a);
    assert_eq!(s.next(0.0), Next::Run(b));
    assert_eq!(s.next(0.0), Next::Run(a));
    assert_eq!(s.next(0.0), Next::Idle);
}

#[test]
fn a_sleeper_runs_only_after_its_time() {
    let mut s = Scheduler::new();
    let a = s.add();
    s.next(0.0);
    s.sleep(a, 10.0);
    assert_eq!(s.next(5.0), Next::SleepUntil(10.0));
    assert_eq!(s.next(10.0), Next::Run(a));
}

#[test]
fn notify_wakes_every_waiter_on_that_signal_only() {
    let mut s = Scheduler::new();
    let (a, b, c) = (s.add(), s.add(), s.add());
    for _ in 0..3 { s.next(0.0); }
    s.wait(a, 1, None);
    s.wait(b, 1, Some(100.0));
    s.wait(c, 2, None);
    s.notify_all(1);
    assert_eq!(s.next(0.0), Next::Run(a));
    assert_eq!(s.next(0.0), Next::Run(b));
    assert!(!s.timed_out(b));
    assert_eq!(s.next(0.0), Next::Idle);
}

#[test]
fn a_wait_with_a_deadline_ends_by_time() {
    let mut s = Scheduler::new();
    let a = s.add();
    s.next(0.0);
    s.wait(a, 1, Some(7.0));
    assert_eq!(s.next(1.0), Next::SleepUntil(7.0));
    assert_eq!(s.next(8.0), Next::Run(a));
    assert!(s.timed_out(a));
}
```

- [ ] **Step 2: Run** `cargo test --release --test sched`. Expected: compile error, `host::sched` unknown.
- [ ] **Step 3: Implement** the scheduler. Run: 4 passed. Commit `browser: the scheduler`.
- [ ] **Step 4: Write the failing check** `wasm/test/threads.mjs`: with `sched.js`'s driver it runs the `web-test` export `selftest_threads()` as the first task and asserts:

```js
assert.equal(result, 'turns a1 b1 a2 b2 a3 b3; woke 10 20; timed out yes; spin ended yes; spoiled 0');
// hidden 200 ms in the middle of a 20 ms sleep: the guest clock does not see the time away
assert.ok(hiddenRun.guestMs < 60, hiddenRun.guestMs);
```

The self test: two tasks hand a `Mutex` counter to each other through a `Signal`, each keeping 64 KB on its stack across every wait and counting changed bytes; sleepers of 20 and 10 ms note the order they wake; a 5 ms wait nobody notifies times out; one task spins on a flag another sets, giving up its turn through `rt_yield`.

- [ ] **Step 5: Implement the browser side.**
  - `sched.js` exports `suspend` (Suspending), `spawn(task, stackTop)`, `drive(exports)`; the runtime exports `sched_next(now: f64) -> i32` (a task, or -1), `sched_wake_at() -> f64` (or -1), `task_main(task: i32)`, `set_hidden(bool)`. `drive` saves `__stack_pointer` when a task pauses, sets the main stack while none runs, restores the task's before it goes on, and switches through a `MessageChannel`. It starts no task while the page is hidden.
  - `host::web::thread`: a task's 1 MB in-memory stack is a `Vec` with a marker at its low end, checked at each pause (`panic!("guest thread stack overflow")`); around every pause `ThreadState::take()`/`restore()`; `set_hidden(false)` puts the guest clock back with `kernel32::set_guest_us`.
  - The platform: `TURN` and the kernel objects' and suspended threads' condvars become `Signal`; `create_thread` takes the guest thread id in the creating thread and drops the channel; `misc` timers, `dsound`'s silent mixer and `PlaySound` wait, `user32`'s menu sleep, `fps`, `Sleep`, `dshow` and `dplay` use `host::thread`. On wasm32 `turn_yield` is give, `yield_now`, take; `rt_yield` sets `rt_countdown` back to `200_000`. A lock still held at a pause shows as the panic "cannot recursively acquire mutex": drop it before the wait.
  - `web_rules.rs` gains:

```rust
#[test]
fn threads_come_from_host() {
    forbid("threads", |l| ["std::thread::spawn", "std::thread::sleep", "std::thread::Builder", "std::thread::yield_now"].iter().any(|s| l.contains(s)));
}
```

- [ ] **Step 6: Run** `cargo test --release`, the build, `boot.mjs` and `threads.mjs`. Expected: all pass.
- [ ] **Step 7: Commit** `browser: guest threads as paused stacks`.

---

### Task 4: The game's files

**Files:**
- Create: `src/host/tree.rs`, `src/host/web/fs.rs`, `wasm/web/files.js`, `wasm/tools/serve.mjs`, `wasm/test/files.mjs`
- Modify: `src/host/mod.rs`, `src/platform/*.rs` (every `std::fs` and `Path::exists` on the browser's path), `tests/web_rules.rs`
- Test: `tests/tree.rs`, `wasm/test/files.mjs`

**Interfaces:**
- Consumes: `host::sync::Signal`.
- Produces:

```rust
// host/tree.rs — plain logic; '/'-separated paths from the data folder's top, matched without case
impl Tree {
    pub const fn new() -> Tree;
    pub fn add_file(&mut self, path: &str, size: u64);
    pub fn get(&self, path: &str) -> Option<Entry<'_>>;              // Entry { path (real case), size, dir }
    pub fn names(&self, dir: &str) -> Option<Vec<&str>>;             // sorted, real case
    pub fn remove(&mut self, path: &str) -> bool;
}
// host::fs: std::fs natively, plus `exists`, `is_dir`, `is_file` (&Path) -> bool. On wasm32 the
// same names, with the methods platform/ calls (the compiler lists them): File, OpenOptions,
// read, read_to_string, write, rename, read_dir, create_dir_all, remove_file.
```

and the page's side: `files.js` exports `request(id, ptr, len)`; the runtime exports `set_manifest(json: &str) -> Result<(), String>` (`[["FCopLAPD/febmp.bin", 1234], ...]`), `file_arrived(id: u32, bytes: Vec<u8>)`, `file_failed(id: u32)`. In the browser the game folder is `/data/FCopLAPD`.

- [ ] **Step 1: Write the failing test** `tests/tree.rs`

```rust
use fcop::host::tree::Tree;

#[test]
fn paths_match_without_case_and_keep_their_own() {
    let mut t = Tree::new();
    t.add_file("FCopLAPD/Missions/M2C", 5);
    let e = t.get("fcoplapd/missions/m2c").unwrap();
    assert_eq!((e.path, e.size, e.dir), ("FCopLAPD/Missions/M2C", 5, false));
    assert!(t.get("FCopLAPD/missions").unwrap().dir);
    assert!(t.get("FCopLAPD/missions/m3").is_none());
}

#[test]
fn a_folder_lists_its_names_sorted() {
    let mut t = Tree::new();
    t.add_file("a/c", 1);
    t.add_file("a/B/d", 1);
    assert_eq!(t.names("A").unwrap(), ["B", "c"]);
    assert!(t.names("a/c").is_none());
    assert!(t.remove("A/C"));
    assert_eq!(t.names("a").unwrap(), ["B"]);
}
```

- [ ] **Step 2: Run** `cargo test --release --test tree`: compile error. **Implement** `Tree`; run: 2 passed. Commit `browser: the file list`.
- [ ] **Step 3: Write the failing check** `wasm/test/files.mjs`: made-up files served from memory through `files.js`'s `configure({ fetcher, cache })`, no game data; a task runs `selftest_files()`:

```js
await assert.rejects(async () => glue.set_manifest('[["FCopLAPD/Missions/M2C",5]]'), /febmp\.bin/);
glue.set_manifest(manifest);
assert.equal(await run('selftest_files'), 'read hello; listed a b; missing no; written back yes; fetched 1');
// the same file with another size is fetched again, the same size is taken from the cache
assert.deepEqual(await fetchTwice(sizeThenChanged), ['cache', 'network']);
```

- [ ] **Step 4: Implement.** `host::web::fs`: the manifest makes the `Tree`; opening a file not yet held asks `files.js` and waits on a `Signal`; written and new files live in memory (kept across visits in a later plan). `set_manifest` refuses a list without `FCopLAPD/febmp.bin` or without anything under `FCopLAPD/Missions/`, naming what is missing. `files.js` keeps downloads in Cache Storage under `data/<path>?size=<n>`. `serve.mjs --site <dir> --data <dir> --port <n>`: the site, `/data/manifest.json` (every file under `FCopLAPD/` and `Video/` except `.exe` and `.dll`) and the files; it only reads and refuses paths with `..`. Switch `platform/`'s file uses to `host::fs`, and a path's `.exists()`, `.is_dir()`, `.is_file()` (all false in a browser) to the functions there. `web_rules.rs` gains:

```rust
#[test]
fn files_come_from_host() {
    forbid("files", |l| ["std::fs", ".exists()", ".is_dir()", ".is_file()"].iter().any(|s| l.contains(s)));
}
```

- [ ] **Step 5: Run** `cargo test --release`, the build and `files.mjs`. Expected: all pass.
- [ ] **Step 6: Commit** `browser: game files fetched as they are opened`.

---

### Task 5: The menu in the page

**Files:**
- Create: `wasm/web/index.html`, `wasm/web/main.js`, `wasm/test/cdp.mjs`, `wasm/test/menu.mjs`
- Modify: `src/web.rs`, `src/platform/{window_web.rs, gl.rs, dshow.rs, menumusic.rs}`, `wasm/runtime/src/lib.rs`, `wasm/README.md`, `PLAN.md`
- Test: `wasm/test/menu.mjs`

**Interfaces:**
- Consumes: everything above.
- Produces: runtime exports `start()` (run as the first task), `resize(w: u32, h: u32)`, `input_move(x: i32, y: i32)`, `input_button(n: u8, down: bool)`, `input_key(code: &str, down: bool, repeat: bool)`, `input_char(c: u8)`, `input_wheel(lines: i32)`, `input_focus(on: bool)`; positions in canvas pixels. `Gl::from_canvas(&web_sys::HtmlCanvasElement) -> Gl`. With `web-test`: `frames() -> u32`, `probe(x, y, w, h) -> u32` (a hash of that part of the last 640x480 frame).

- [ ] **Step 1: Write the failing check** `wasm/test/menu.mjs` (needs `FCOP_DATA`; `cdp.mjs` starts Chrome from `CHROME` headless and muted with its own temporary profile, speaks the DevTools protocol over Node's `WebSocket`, collects console errors, and removes the profile):

```js
await page.open(url);
await page.until('fcop.frames() > 0', 60_000);
assert((await page.screenshot()).length > 100_000, 'the menu is painted, not a black canvas');
const start = [420, 290, 130, 30];               // START in the 640x480 frame, around (484, 303)
for (const viewport of [[1280, 960], [1000, 900], [1000, 900, 1.5]]) { // width, height, display scale
  await page.resize(...viewport);
  await page.mouseToFrame(20, 20);
  const before = await page.probe(start);
  await page.mouseToFrame(484, 303);
  await page.until(`fcop.probe(${start}) !== ${before}`, 5_000);   // the item lights up
}
await page.minimize(); await page.sleep(1500); await page.restore();
await page.mouseToFrame(20, 20); await page.mouseToFrame(484, 303);
await page.until(`fcop.frames() > ${await page.frames()}`, 5_000); // it goes on
assert.deepEqual(page.errors, []);

const bare = await browser.page({ before: 'delete WebAssembly.Suspending' });
await bare.open(url);
assert.match(await bare.text('#status'), /JSPI/);
```

- [ ] **Step 2: Run** it: FAIL, no `index.html`.
- [ ] **Step 3: Implement.**
  - `index.html` and `main.js`: a full-window canvas and a status line. Before loading, check `'Suspending' in WebAssembly` and WebGL2 and say which is missing. Then load, fetch the manifest, `drive` the scheduler, run `start`, pass canvas size and events (client position × device pixel ratio).
  - `window_web.rs`: `pump(wait)` drains the input queue (positions mapped with `input::fit` as natively), then sleeps `wait`, or yields if 8 ms passed since the last yield; `present` draws through `Gl`, and the next `pump` first waits for the browser's next frame (a `Signal` the page notifies from `requestAnimationFrame` through the export `frame_shown()`, at most 100 ms); `set_overlay`, `hide_cursor`, `window_size`, `frame_size`, `display_modes`, `key_name` as natively; fullscreen, V-Sync, window size and video do nothing.
  - `web.rs` `start`: panic hook, `install`, `Image::from_bytes`, `load_game`, run the entry. Videos end at once (`dshow`'s no-video path) and `menumusic::poll` does nothing on wasm32; both are step 4 of the design.
- [ ] **Step 4: Run** the build and `menu.mjs`. Expected: pass. Then `boot.mjs`, `threads.mjs`, `files.mjs`, `cargo test --release`, `cargo test --release --features translate`: all pass.
- [ ] **Step 5: Document** in `wasm/README.md` how to build, serve and test (with `<game folder>` placeholders), and in `PLAN.md` section 4 what works and what does not.
- [ ] **Step 6: Commit** `browser: the main menu`.
- [ ] **Step 7: Show it.** Write the local, uncommitted `.claude/launch.json` with a configuration `fcop-web` (`node wasm/tools/serve.mjs --site wasm/build/site --data <game folder> --port 8410`), open it in the built-in browser and tell the user what works.

---

### Task 6: Prove two more forms of range check

**Files:**
- Modify: `src/discover.rs` (`prove_tables`), `src/lift.rs` (`proven_table`), `PLAN.md`
- Test: `tests/jumptable.rs`, `tests/translated.rs`

**Interfaces:**
- Consumes: `Func::proven`.
- Produces: `Func::maps: HashMap<u32, (u32, u32)>` — a proven jump's byte map (address, length), for the lifter's rewritten-code guard.

- [ ] **Step 1: Write the failing tests** in `tests/jumptable.rs`, each assembled with `CodeAssembler`, a table of 3 entries, asserting on `proven.contains(&jmp)`:

| Test | Before the `jmp [r*4+table]` | Proven |
|---|---|---|
| `a_check_with_moves_in_between_is_proven` | `cmp eax,2` · `mov ecx,[esp+8]` · `ja default` | yes |
| `flags_set_in_between_are_not_proven` | `cmp eax,2` · `add ecx,1` · `ja default` | no |
| `an_index_rewritten_in_between_is_not_proven` | `cmp eax,2` · `mov eax,ecx` · `ja default` | no |
| `a_byte_map_switch_is_proven` | `cmp eax,3` · `ja default` · `xor edx,edx` · `mov dl,[eax+map]`, map `0,1,1,2`, `jmp [edx*4+table]` | yes |
| `a_byte_map_past_the_table_is_not_proven` | the same with map `0,1,1,3` | no |
| `a_byte_map_without_cleared_register_is_not_proven` | the same without `xor edx,edx` | no |

- [ ] **Step 2: Run** `cargo test --release --test jumptable`. Expected: the two "is proven" tests fail, the rest pass.
- [ ] **Step 3: Implement.** Walking back from the jump: skip instructions that neither set flags nor write the index register and are no jump target, to the `ja`/`jae`; from it the same way to the `cmp`. For the byte map: `xor r,r` and `mov r8,[index+map]` (or `movzx r,byte ptr [index+map]`) between the check and the jump; the entries needed are the map's largest byte over the checked indices, plus one; record the map. `proven_table` also refuses a jump whose map bytes are rewritten by the program.
- [ ] **Step 4: Run** `cargo test --release --features translate`, then with `FCOP_EXE` the translation and the whole-game check (`cargo test --release --features translate --test game -- --ignored`). Expected: 0 differ; `report.txt` names fewer than 16 functions that cannot nest (38 before). Record what remains.
- [ ] **Step 5: Commit** `discover: prove byte-map switches and checks with moves in between`.
