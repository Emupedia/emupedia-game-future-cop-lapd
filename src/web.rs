//! The browser build's start: the dispatch table of the translated game, then the game as on
//! the desktop (`wasm/runtime` is the crate the page loads).

use crate::image::Image;
use crate::rt::{Cpu, DISPATCH, Dispatch};

#[cfg(feature = "web-test")]
pub mod selftest;

/// A panic's message and place go to the console (a panic stops the page's WebAssembly, which
/// by itself only says "unreachable").
pub fn hook_panics() {
    std::panic::set_hook(Box::new(|info| web_sys::console::error_1(&info.to_string().into())));
}

/// For `wasm/test`: the milliseconds a 2 ms wait on the clock took, also printed.
#[cfg(feature = "web-test")]
pub fn clock_probe() -> f64 {
    let t = crate::host::time::Instant::now();
    while t.elapsed().as_micros() < 2000 {}
    eprintln!("clock: {:?} passed", t.elapsed());
    t.elapsed().as_secs_f64() * 1e3
}

/// Call the translated function in table slot `f`: a function pointer on wasm32 is a slot.
extern "C" fn enter(cpu: *mut Cpu, f: *const u8) {
    let f: extern "C" fn(*mut Cpu) = unsafe { std::mem::transmute(f) };
    f(cpu)
}

/// The game, as `main` runs it on the desktop, with the page's file list and canvas given: the
/// page runs this as the first thread.
pub fn start(exe: &[u8], slots: &[u8]) {
    hook_panics();
    install(slots);
    let img = Image::from_bytes(exe.to_vec()).expect("the built-in EXE");
    let code = crate::platform::run_game(&img, "/data/FCopLAPD".into());
    crate::platform::kernel32::terminate(code);
}

/// Fill the dispatch table from the translator's `slots.bin` (`translate::slot_table`); the game
/// module's functions are in the table already.
pub fn install(slots: &[u8]) {
    let w: Vec<u32> = slots.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let foreign_stub = w[0] as usize;
    let n = w[1] as usize;
    let table = w[2..][..2 * n].chunks_exact(2).map(|p| (p[0], p[1] as usize)).collect();
    let hooked = w[2 + 2 * n] as usize;
    let hooks = w[3 + 2 * n..][..2 * hooked]
        .chunks_exact(2)
        .map(|p| {
            let hook = crate::platform::HOOKS.iter().find(|h| h.0.at() == p[0]);
            let hook = hook.unwrap_or_else(|| panic!("translated with a hook at {:#x} that this build does not have", p[0])).1;
            (p[0], hook, p[1] as usize)
        })
        .collect();
    let _ = DISPATCH.set(Dispatch { table, foreign_stub, enter, hooks });
}
