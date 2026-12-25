//! The browser build as wasm-bindgen reads it: the game's EXE and its translation's slot table
//! built in, and what the page calls. `wasm/build.mjs` sets the two paths.

#[cfg(feature = "web-test")]
mod checks;

use wasm_bindgen::prelude::*;

/// The server's file list, before the game starts (`host::web::fs`); refused with what is missing.
#[wasm_bindgen]
pub fn set_manifest(json: &str) -> Result<(), String> {
    fcop::host::web::fs::set_manifest(json)
}

#[wasm_bindgen]
pub fn file_arrived(id: u32, bytes: Vec<u8>) {
    fcop::host::web::fs::answer(id, Some(bytes));
}

#[wasm_bindgen]
pub fn file_failed(id: u32) {
    fcop::host::web::fs::answer(id, None);
}

#[cfg(feature = "web-test")]
static EXE: &[u8] = include_bytes!(env!("FCOP_EXE"));
#[cfg(feature = "web-test")]
static SLOTS: &[u8] = include_bytes!(concat!(env!("FCOP_GAME_DIR"), "/slots.bin"));
