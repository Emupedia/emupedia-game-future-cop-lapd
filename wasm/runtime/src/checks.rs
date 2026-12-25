//! What the checks in `wasm/test` call.

use crate::{EXE, SLOTS};
use fcop::image::Image;
use fcop::platform;
use fcop::ver::Us;
use wasm_bindgen::prelude::*;

/// The game's own strchr finds 'l' in "hello": 2.
#[wasm_bindgen]
pub fn smoke() -> u32 {
    fcop::web::hook_panics();
    fcop::web::install(SLOTS);
    let img = Image::from_bytes(EXE.to_vec()).expect("the EXE");
    let mut c = platform::load_game(&img, "/data/FCopLAPD".into());
    let text = platform::new_cstr("hello");
    platform::guest_call(&mut c, Us(0x4780d0).at(), &[text, 'l' as u32]) - text
}

#[wasm_bindgen]
pub fn selftest_clock() -> f64 {
    fcop::web::hook_panics();
    fcop::web::clock_probe()
}

#[link(wasm_import_module = "./sched.js")]
unsafe extern "C" {
    fn suspend();
}

/// A pause and back: the import is reached as the scheduler's will be.
#[unsafe(no_mangle)]
pub extern "C" fn pause_probe() -> u32 {
    unsafe { suspend() };
    7
}
