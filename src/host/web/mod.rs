//! The browser's side of `host`.

pub mod fs;
pub mod thread;

#[link(wasm_import_module = "./page.js")]
unsafe extern "C" {
    fn exited(code: u32);
    fn shader_refused(why: *const u8, length: usize);
}

/// The graphics did not take a shader the game cannot do without: the page judges it.
pub fn refused_shader(why: &str) {
    unsafe { shader_refused(why.as_ptr(), why.len()) };
}

/// The game has ended: the page says so, and this never returns.
pub fn exit(code: u32) -> ! {
    unsafe { exited(code) };
    core::arch::wasm32::unreachable()
}
