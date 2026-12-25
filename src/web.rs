//! The browser build's start: the dispatch table of the translated game, then the game as on
//! the desktop (`wasm/runtime` is the crate the page loads).

use crate::rt::{Cpu, DISPATCH, Dispatch};

/// Call the translated function in table slot `f`: a function pointer on wasm32 is a slot.
extern "C" fn enter(cpu: *mut Cpu, f: *const u8) {
    let f: extern "C" fn(*mut Cpu) = unsafe { std::mem::transmute(f) };
    f(cpu)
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
