//! What the platform layer asks of the system it runs on. Natively this is `std`; the browser
//! build (wasm32) has no clock, threads or files of its own and gets them from here.
//! (`tests/web_rules.rs` keeps the platform layer from going to `std` for them.)

/// The clock.
pub mod time {
    #[cfg(not(target_arch = "wasm32"))]
    pub use std::time::{Instant, SystemTime, UNIX_EPOCH};
    #[cfg(target_arch = "wasm32")]
    pub use web_time::{Instant, SystemTime, UNIX_EPOCH};
}

pub mod sched;
#[cfg(target_arch = "wasm32")]
pub mod web;
