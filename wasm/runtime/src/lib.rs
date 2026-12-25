//! The browser build as wasm-bindgen reads it: the game's EXE and its translation's slot table
//! built in, and what the page calls. `wasm/build.mjs` sets the two paths.

#[cfg(feature = "web-test")]
mod checks;

#[cfg(feature = "web-test")]
static EXE: &[u8] = include_bytes!(env!("FCOP_EXE"));
#[cfg(feature = "web-test")]
static SLOTS: &[u8] = include_bytes!(concat!(env!("FCOP_GAME_DIR"), "/slots.bin"));
