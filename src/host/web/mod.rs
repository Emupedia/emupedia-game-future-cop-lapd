//! The browser's side of `host`.

pub mod fs;
pub mod thread;

#[link(wasm_import_module = "./page.js")]
unsafe extern "C" {
    fn exited(code: u32);
}

/// The game has ended: the page says so, and this never returns.
pub fn exit(code: u32) -> ! {
    unsafe { exited(code) };
    core::arch::wasm32::unreachable()
}
