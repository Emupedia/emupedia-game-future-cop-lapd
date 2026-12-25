//! The browser build's memory and table layout: one set of numbers, in the code and in the
//! linker's arguments.

use fcop::rt::layout::*;

#[test]
fn the_linker_gets_the_layout_the_code_uses() {
    let config = include_str!("../wasm/runtime/.cargo/config.toml");
    for arg in [format!("--global-base={}", GUEST_BASE + GUEST_SPAN), format!("--table-base={RUNTIME_TABLE_BASE}"), format!("stack-size={MAIN_STACK}")] {
        assert!(config.contains(&arg), "{arg} is missing");
    }
}

#[test]
fn the_parts_do_not_overlap() {
    assert_eq!(GUEST_BASE, 0x0100_0000);
    assert!(MAIN_STACK <= GUEST_BASE);
    assert!(GAME_TABLE_BASE < RUNTIME_TABLE_BASE);
}
