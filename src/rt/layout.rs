//! The browser build's memory and table layout. One linear memory: the runtime's main stack
//! from 0, the guest's memory from `GUEST_BASE`, the runtime's data and heap above the guest
//! (`--global-base` in `wasm/runtime/.cargo/config.toml`, which must say the same numbers).

/// where guest address 0 sits in linear memory (above the main stack, which grows down to 0)
pub const GUEST_BASE: u32 = 0x0100_0000;
/// the guest's part of linear memory: the game's image, stacks and heap
pub const GUEST_SPAN: u32 = 0x2000_0000;
/// the runtime's main stack
pub const MAIN_STACK: u32 = 0x80_0000;
/// the first table slot of the translated functions
pub const GAME_TABLE_BASE: u32 = 0x1_0000;
/// the first table slot of the runtime's own functions, past the game's
pub const RUNTIME_TABLE_BASE: u32 = 0x2_0000;
