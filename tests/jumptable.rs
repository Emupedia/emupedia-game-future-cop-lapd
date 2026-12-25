//! Which jump tables discovery proves complete: those whose range check, just before the jump,
//! allows no more indices than the table has. The translator leaves their misses out.

mod common;

use common::*;
use fcop::discover::{Code, Program};
use fcop::image::{Image, Section};
use fcop::rt::EAX;
use iced_x86::code_asm::*;
use iced_x86::{Decoder, DecoderOptions, FlowControl, IcedError};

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

const TABLE: u32 = TEXT + 0x80;
const MAP: u32 = TEXT + 0xc0;

/// `mov eax,[esp+4]`, the range check `check` lays out, `jmp [index*4+TABLE]`, three cases and
/// a default; the cases' table at TABLE and `map` at MAP. Returns the bytes and where the `jmp` is.
fn checked_switch(index: AsmRegister32, map: &[u8], check: impl Fn(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError>) -> (Vec<u8>, u32) {
    let mut a = CodeAssembler::new(32).unwrap();
    let default = &mut a.create_label();
    a.mov(eax, dword_ptr(esp + 4)).unwrap();
    check(&mut a, *default).unwrap();
    a.jmp(dword_ptr(index * 4 + TABLE as i32)).unwrap();
    for case in 1..=3 {
        a.mov(eax, 10 * case).unwrap();
        a.ret().unwrap();
    }
    a.set_label(default).unwrap();
    a.mov(eax, 99).unwrap();
    a.ret().unwrap();
    let mut bytes = a.assemble(TEXT as u64).unwrap();
    let jmp = Decoder::with_ip(32, &bytes, TEXT as u64, DecoderOptions::NONE).into_iter().find(|i| i.flow_control() == FlowControl::IndirectBranch).expect("the jmp");
    bytes.resize((TABLE - TEXT) as usize, 0xcc);
    // each case is `mov eax,n` (5 bytes) and `ret`
    for case in 0..3 {
        bytes.extend((jmp.next_ip32() + 6 * case).to_le_bytes());
    }
    bytes.resize((MAP - TEXT) as usize, 0);
    bytes.extend_from_slice(map);
    bytes.resize(bytes.len() + 16, 0);
    (bytes, jmp.ip32())
}

/// Whether discovery proves the switch's table, which it must find in any case.
fn proves(index: AsmRegister32, map: &[u8], check: impl Fn(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError>) -> bool {
    let (bytes, jmp) = checked_switch(index, map, check);
    let p = program(&bytes);
    assert!(p.fns[&TEXT].tables.contains_key(&jmp), "the table must be found");
    p.fns[&TEXT].proven.contains(&jmp)
}

/// `cmp eax,2`, `between`, `ja default`.
fn check_with(between: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> impl Fn(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError> {
    move |a, default| {
        a.cmp(eax, 2)?;
        between(a)?;
        a.ja(default)
    }
}

#[test]
fn a_check_with_moves_in_between_is_proven() {
    assert!(proves(eax, &[], check_with(|a| a.mov(ecx, dword_ptr(esp + 8)))));
}

#[test]
fn flags_set_in_between_are_not_proven() {
    assert!(!proves(eax, &[], check_with(|a| a.add(ecx, 1))));
}

#[test]
fn an_index_rewritten_in_between_is_not_proven() {
    assert!(!proves(eax, &[], check_with(|a| a.mov(eax, ecx))));
}

/// `cmp eax,3`, `ja default`, and the case's number from the byte map into edx.
fn byte_map(clear: bool) -> impl Fn(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError> {
    move |a, default| {
        a.cmp(eax, 3)?;
        a.ja(default)?;
        if clear {
            a.xor(edx, edx)?;
        }
        a.mov(dl, byte_ptr(eax + MAP as i32))
    }
}

#[test]
fn a_byte_map_switch_is_proven() {
    assert!(proves(edx, &[0, 1, 1, 2], byte_map(true)));
}

#[test]
fn a_byte_map_past_the_table_is_not_proven() {
    assert!(!proves(edx, &[0, 1, 1, 3], byte_map(true)));
}

#[test]
fn a_byte_map_without_a_cleared_register_is_not_proven() {
    assert!(!proves(edx, &[0, 1, 1, 2], byte_map(false)));
}
