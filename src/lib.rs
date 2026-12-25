//! Future Cop: L.A.P.D. (1998) recompiled to native code with Cranelift.
//!
//! The player's FCopLAPD.exe is decoded (iced-x86), every function is lifted to Cranelift IR
//! and compiled to host code; game pointers stay 32-bit in a 4 GB guest address space.

// The browser has no standard output or error: what the platform layer prints goes to the
// console. (Ahead of the modules: a macro is seen by the code after it.)
#[cfg(target_arch = "wasm32")]
macro_rules! eprintln {
    ($($t:tt)*) => { web_sys::console::log_1(&format!($($t)*).into()) };
}
#[cfg(target_arch = "wasm32")]
macro_rules! eprint {
    ($($t:tt)*) => { web_sys::console::log_1(&format!($($t)*).into()) };
}

#[cfg(target_os = "android")]
pub mod android;
pub mod discover;
pub mod export;
pub mod host;
pub mod icon;
pub mod image;
pub mod iso;
#[cfg(not(target_arch = "wasm32"))]
pub mod jit;
pub mod launcher;
pub mod lift;
pub mod mission;
pub mod mpeg;
pub mod platform;
pub mod ps1;
pub mod rt;
pub mod setup;
pub mod smc;
pub mod sounds;
pub mod splash;
#[cfg(not(target_arch = "wasm32"))]
pub mod start;
#[cfg(feature = "translate")]
pub mod translate;
pub mod ver;
#[cfg(target_arch = "wasm32")]
pub mod web;
