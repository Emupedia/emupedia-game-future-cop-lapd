//! Which jump tables discovery proves complete: those whose range check, just before the jump,
//! allows no more indices than the table has. The translator leaves their misses out.

mod common;

use common::*;
use fcop::discover::{Code, Program};
use fcop::image::{Image, Section};
use fcop::rt::EAX;
use iced_x86::IcedError;
use iced_x86::code_asm::CodeAssembler;

/// `switch (arg) { 0 => 10, 1 => 20, 2 => 30, _ => 99 }` at 0x401000, the `jmp` at 0x401009.
#[rustfmt::skip]
const SWITCH: [u8; 52] = [
    0x8b, 0x44, 0x24, 0x04,                         // mov eax,[esp+4]
    0x83, 0xf8, 0x02,                               // cmp eax,2
    0x77, 0x19,                                     // ja default
    0xff, 0x24, 0x85, 0x28, 0x10, 0x40, 0x00,       // jmp [eax*4+0x401028]
    0xb8, 0x0a, 0x00, 0x00, 0x00, 0xc3,             // mov eax,10; ret
    0xb8, 0x14, 0x00, 0x00, 0x00, 0xc3,             // mov eax,20; ret
    0xb8, 0x1e, 0x00, 0x00, 0x00, 0xc3,             // mov eax,30; ret
    0xb8, 0x63, 0x00, 0x00, 0x00, 0xc3,             // default: mov eax,99; ret
    0x10, 0x10, 0x40, 0x00, 0x16, 0x10, 0x40, 0x00, 0x1c, 0x10, 0x40, 0x00,
];

/// The check replaced by five nops.
fn unchecked() -> Vec<u8> {
    let mut b = SWITCH.to_vec();
    b[4..9].fill(0x90);
    b
}

/// `and eax,3` in its place: four indices, three entries.
fn wide_mask() -> Vec<u8> {
    let mut b = SWITCH.to_vec();
    b[4..9].copy_from_slice(&[0x83, 0xe0, 0x03, 0x90, 0x90]);
    b
}

/// The default case jumps back to the `jmp`, past the check.
fn bypass() -> Vec<u8> {
    let mut b = SWITCH[..34].to_vec();
    b.extend([0xb8, 0x63, 0x00, 0x00, 0x00, 0xeb, 0xe0, 0x90, 0x90, 0x90]);
    b.extend([0x10, 0x10, 0x40, 0x00, 0x16, 0x10, 0x40, 0x00, 0x1c, 0x10, 0x40, 0x00]);
    b[12] = 0x2c; // the table moved
    b
}

fn program(bytes: &[u8]) -> Program {
    let n = bytes.len() as u32;
    let img = Image { data: bytes.to_vec(), base: 0x400000, entry: TEXT, sections: vec![Section { name: ".text".into(), va: TEXT, vsize: n, raw: 0, rsize: n }] };
    Program::build(&mut Code::new(&img), &[(TEXT, TEXT + n, "switch".to_string())])
}

#[test]
fn a_range_checked_table_is_proven() {
    assert!(program(&SWITCH).fns[&TEXT].proven.contains(&0x401009));
}

#[test]
fn an_unchecked_table_is_not_proven() {
    assert!(program(&unchecked()).fns[&TEXT].proven.is_empty());
}

#[test]
fn a_mask_wider_than_the_table_is_not_proven() {
    assert!(program(&wide_mask()).fns[&TEXT].proven.is_empty());
}

#[test]
fn a_jump_past_the_check_is_not_proven() {
    let p = program(&bypass());
    assert!(p.fns[&TEXT].tables.contains_key(&0x401009), "the table must still be found");
    assert!(p.fns[&TEXT].proven.is_empty());
}

fn switch(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.db(&SWITCH)
}

#[test]
fn the_switch_still_switches() {
    let g = Guest::new(&[("switch", switch as Snippet)]);
    for (n, want) in [(0, 10), (1, 20), (2, 30), (3, 99), (u32::MAX, 99)] {
        assert_eq!(g.call(0, &[n]).r[EAX], want);
    }
}
