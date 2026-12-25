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

/// Threads. In the browser each is a paused WebAssembly stack and only one runs at a time.
pub mod thread {
    #[cfg(not(target_arch = "wasm32"))]
    pub use std::thread::{JoinHandle, sleep, yield_now};
    #[cfg(target_arch = "wasm32")]
    pub use super::web::thread::{JoinHandle, sleep, spawn, spawn_named, yield_now};

    /// A new thread, with a stack as large as guest code needs.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn(f: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
        std::thread::Builder::new().stack_size(64 << 20).spawn(f).expect("cannot start a thread")
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn_named(name: &str, f: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
        std::thread::Builder::new().name(name.into()).spawn(f).expect("cannot start a thread")
    }
}

/// Waiting for another thread.
pub mod sync {
    use super::time::Instant;
    use std::sync::{Mutex, MutexGuard};

    /// A condition variable that a thread can also wait on in the browser.
    pub struct Signal(
        #[cfg(not(target_arch = "wasm32"))] std::sync::Condvar,
        // (the browser knows a signal by its address: every one needs its own)
        #[cfg(target_arch = "wasm32")] #[allow(dead_code)] u8,
    );

    impl Default for Signal {
        fn default() -> Signal {
            Signal::new()
        }
    }

    impl Signal {
        #[cfg(not(target_arch = "wasm32"))]
        pub const fn new() -> Signal {
            Signal(std::sync::Condvar::new())
        }

        #[cfg(target_arch = "wasm32")]
        pub const fn new() -> Signal {
            Signal(0)
        }

        /// Wait for `notify_all`, at the latest until `until`; `m` is `g`'s lock, given up
        /// meanwhile. Returns it locked again, and whether the time ran out.
        #[cfg(not(target_arch = "wasm32"))]
        pub fn wait<'a, T>(&self, _m: &'a Mutex<T>, g: MutexGuard<'a, T>, until: Option<Instant>) -> (MutexGuard<'a, T>, bool) {
            let Some(until) = until else { return (self.0.wait(g).unwrap_or_else(|e| e.into_inner()), false) };
            let now = Instant::now();
            if now >= until {
                return (g, true);
            }
            let (g, r) = self.0.wait_timeout(g, until - now).unwrap_or_else(|e| e.into_inner());
            (g, r.timed_out() && Instant::now() >= until)
        }

        #[cfg(target_arch = "wasm32")]
        pub fn wait<'a, T>(&self, m: &'a Mutex<T>, g: MutexGuard<'a, T>, until: Option<Instant>) -> (MutexGuard<'a, T>, bool) {
            drop(g);
            let timed_out = super::web::thread::wait(self.id(), until);
            (m.lock().unwrap_or_else(|e| e.into_inner()), timed_out)
        }

        #[cfg(not(target_arch = "wasm32"))]
        pub fn notify_all(&self) {
            self.0.notify_all();
        }

        #[cfg(target_arch = "wasm32")]
        pub fn notify_all(&self) {
            super::web::thread::notify(self.id());
        }

        #[cfg(target_arch = "wasm32")]
        fn id(&self) -> super::sched::SignalId {
            self as *const Signal as usize as u32
        }
    }
}

/// Files. In the browser: the data the server has, and what the game writes (kept in memory).
/// A path's `exists`, `is_dir` and `is_file` are functions here (`std`'s methods find nothing in
/// a browser).
pub mod fs {
    #[cfg(not(target_arch = "wasm32"))]
    pub use std::fs::{File, OpenOptions, create_dir_all, read, read_dir, read_to_string, remove_file, rename, write};
    #[cfg(target_arch = "wasm32")]
    pub use super::web::fs::{File, OpenOptions, create_dir_all, exists, is_dir, is_file, read, read_dir, read_to_string, remove_file, rename, write};

    #[cfg(not(target_arch = "wasm32"))]
    pub fn exists(p: &std::path::Path) -> bool {
        p.exists()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_dir(p: &std::path::Path) -> bool {
        p.is_dir()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_file(p: &std::path::Path) -> bool {
        p.is_file()
    }
}

pub mod sched;
pub mod tree;
#[cfg(target_arch = "wasm32")]
pub mod web;
