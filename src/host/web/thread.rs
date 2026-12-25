//! Guest threads in the browser: each is a WebAssembly stack that the page pauses (JSPI) and
//! resumes (`wasm/web/sched.js`), with its own part of linear memory for Rust's in-memory stack
//! (two paused threads in one would overwrite each other). `host::sched` picks who runs.
//!
//! No thread runs on the main stack: it is for the page's calls while every thread is paused.

use crate::host::sched::{Next, Scheduler, SignalId, TaskId};
use crate::host::sync::Signal;
use crate::host::time::Instant;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

#[link(wasm_import_module = "./sched.js")]
unsafe extern "C" {
    /// pause the running stack until the scheduler picks its task again
    fn suspend();
    /// a new task, whose in-memory stack starts at `stack_top`
    #[link_name = "spawn"]
    fn spawn_task(task: u32, stack_top: u32);
    /// something became ready: run the scheduler soon
    fn wake();
}

/// a thread's in-memory stack
const STACK: usize = 1 << 20;
/// the first one's: the game's main thread nests deepest
const MAIN_STACK: usize = 4 << 20;
/// at a stack's low end, unchanged while it has not overflowed
const MARKER: [u8; 16] = *b"fcop-stack-guard";

struct Task {
    f: Option<Box<dyn FnOnce() + Send>>,
    stack: Vec<u8>,
}

struct Tasks {
    sched: Scheduler,
    tasks: BTreeMap<TaskId, Task>,
    /// the task running now
    current: TaskId,
    /// finished tasks, whose stacks are freed once nothing runs on them
    over: Vec<TaskId>,
    /// the next time something is due, as `sched_next` last found it
    wake_at: Option<f64>,
}

static TASKS: Mutex<Tasks> = Mutex::new(Tasks { sched: Scheduler::new(), tasks: BTreeMap::new(), current: 0, over: Vec::new(), wake_at: None });

fn tasks() -> MutexGuard<'static, Tasks> {
    TASKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The scheduler's clock, in milliseconds.
fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

fn add(bytes: usize, f: Option<Box<dyn FnOnce() + Send>>) -> TaskId {
    let mut stack = vec![0u8; bytes];
    stack[..MARKER.len()].copy_from_slice(&MARKER);
    let top = ((stack.as_ptr() as usize + bytes) & !15) as u32;
    let id = {
        let mut t = tasks();
        let id = t.sched.add();
        t.tasks.insert(id, Task { f, stack });
        id
    };
    unsafe { spawn_task(id, top) };
    id
}

/// Give up the turn: the scheduler has been told what the running task waits for.
fn pause() {
    {
        let t = tasks();
        if let Some(task) = t.tasks.get(&t.current) {
            assert!(task.stack[..MARKER.len()] == MARKER, "guest thread stack overflow");
        }
    }
    // (a test build refuses what would break the page: a pause while the window or the 3D
    // renderer is in use, which the page's next call or another thread then finds taken)
    #[cfg(feature = "web-test")]
    assert!(!crate::platform::window::borrowed() && !crate::platform::glide::borrowed(), "a pause with the window or the 3D renderer borrowed");
    // what the platform keeps per thread is one set of variables here
    let state = crate::platform::ThreadState::take();
    unsafe { suspend() };
    state.restore();
}

/// The end of a thread, for who waits for it.
type Done = Arc<(Mutex<bool>, Signal)>;

pub struct JoinHandle<T> {
    done: Done,
    of: std::marker::PhantomData<T>,
}

impl JoinHandle<()> {
    pub fn join(self) -> Result<(), ()> {
        let (over, signal) = &*self.done;
        let mut g = over.lock().unwrap_or_else(|e| e.into_inner());
        while !*g {
            g = signal.wait(over, g, None).0;
        }
        Ok(())
    }
}

pub fn spawn(f: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    let done: Done = Arc::new((Mutex::new(false), Signal::new()));
    let theirs = done.clone();
    add(STACK, Some(Box::new(move || {
        f();
        *theirs.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        theirs.1.notify_all();
    })));
    JoinHandle { done, of: std::marker::PhantomData }
}

pub fn spawn_named(_name: &str, f: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    spawn(f)
}

pub fn yield_now() {
    {
        let mut t = tasks();
        let me = t.current;
        t.sched.yield_now(me);
    }
    pause();
}

pub fn sleep(d: Duration) {
    {
        let mut t = tasks();
        let me = t.current;
        t.sched.sleep(me, now() + d.as_secs_f64() * 1e3);
    }
    pause();
}

/// Wait for `notify(on)`, at the latest until `until`; whether the time ran out.
pub fn wait(on: SignalId, until: Option<Instant>) -> bool {
    let until = until.map(|u| now() + u.saturating_duration_since(Instant::now()).as_secs_f64() * 1e3);
    let me = {
        let mut t = tasks();
        let me = t.current;
        t.sched.wait(me, on, until);
        me
    };
    pause();
    tasks().sched.timed_out(me)
}

pub fn notify(on: SignalId) {
    tasks().sched.notify_all(on);
    unsafe { wake() };
}

// ---- what the page calls (on the main stack, while every thread is paused) ----------------------

/// The first thread, which runs one of the page's exports; returns its task.
#[unsafe(no_mangle)]
pub extern "C" fn sched_main() -> u32 {
    add(MAIN_STACK, None)
}

/// The task to run now, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn sched_next() -> i32 {
    let mut t = tasks();
    for id in std::mem::take(&mut t.over) {
        t.tasks.remove(&id);
    }
    t.wake_at = None;
    match t.sched.next(now()) {
        Next::Run(id) => {
            t.current = id;
            id as i32
        }
        Next::SleepUntil(at) => {
            t.wake_at = Some(at);
            -1
        }
        Next::Idle => -1,
    }
}

/// Milliseconds until something is due (after `sched_next` found nothing ready), or -1.
#[unsafe(no_mangle)]
pub extern "C" fn sched_delay() -> f64 {
    tasks().wake_at.map_or(-1.0, |at| (at - now()).max(0.0))
}

/// What a spawned task runs.
#[unsafe(no_mangle)]
pub extern "C" fn task_main(task: u32) {
    let f = tasks().tasks.get_mut(&task).and_then(|t| t.f.take());
    if let Some(f) = f {
        f()
    }
    // the next thread to start would else find what this one kept in the host's variables
    drop(crate::platform::ThreadState::take());
}

#[unsafe(no_mangle)]
pub extern "C" fn sched_finish(task: u32) {
    let mut t = tasks();
    t.sched.finish(task);
    t.over.push(task);
}

/// The page went out of sight, or is back: the game's clocks do not see the time between.
#[unsafe(no_mangle)]
pub extern "C" fn set_hidden(hidden: u32) {
    static AT: Mutex<Option<u64>> = Mutex::new(None);
    // (the sound output goes on by itself: stop what it mixes too)
    crate::platform::dsound::halt(hidden != 0);
    let mut at = AT.lock().unwrap_or_else(|e| e.into_inner());
    if hidden != 0 {
        at.get_or_insert_with(crate::platform::kernel32::guest_us);
    } else if let Some(us) = at.take() {
        crate::platform::kernel32::set_guest_us(us);
    }
}
