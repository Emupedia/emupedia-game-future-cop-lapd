//! The written module: what the differential tests (every `Guest::call`) cannot show.
#![cfg(feature = "translate")]

mod common;

use common::translated::Runner;
use common::*;
use fcop::rt::{self, Cpu, EAX, ESP, Event, Memory};
use fcop::translate::{Error, Options, slot_table};
use iced_x86::IcedError;
use iced_x86::code_asm::*;
use std::sync::Mutex;

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());

fn record(cpu: &mut Cpu, e: Event) {
    EVENTS.lock().unwrap().push(e);
    cpu.stop = 1;
}

fn options() -> Options {
    Options { guest_base: 0, table_base: 0, ..Default::default() }
}

/// A CPU record with a stack in the module's memory.
fn record_for(mem: &Memory) -> Cpu {
    let mut cpu = Cpu::new(mem);
    cpu.r[ESP] = 0x001f_fe00;
    cpu
}

fn div_by_zero(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.xor(edx, edx)?;
    a.xor(ecx, ecx)?;
    a.div(ecx)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_division_by_zero_reaches_the_games_handler() {
    rt::set_handler(record);
    let g = Guest::new(&[("div0", div_by_zero as Snippet)]);
    g.call(0, &[]);
    let events = EVENTS.lock().unwrap().clone();
    assert_eq!(events.len(), 2, "one from the machine code, one from the module: {events:?}");
    assert!(matches!(events[0], Event::Trap(_, 0)));
    assert_eq!(events[0], events[1]);
}

fn store(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(eax, 0x1234_5678u32)?;
    a.mov(edx, SCRATCH as i32)?;
    a.mov(dword_ptr(edx), eax)?;
    a.ret()?;
    Ok(())
}

#[test]
fn the_guest_base_is_applied() {
    let t = translated(&[("store", store as Snippet)], &[], &Options { guest_base: 0x2_0000, table_base: 3, ..Default::default() }).unwrap();
    let mut w = Runner::own_memory(&t);
    let mem = Memory::reserve();
    let mut cpu = record_for(&mem);
    w.call(&mut cpu, TEXT);
    let at = |a: u32| u32::from_le_bytes(w.bytes()[a as usize..][..4].try_into().unwrap());
    assert_eq!((at(0x2_0000 + SCRATCH), at(SCRATCH)), (0x1234_5678, 0));
    assert_eq!(cpu.r[EAX], 0x1234_5678);
}

fn countdown(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut top = a.create_label();
    a.mov(ecx, 10_000)?;
    a.set_label(&mut top)?;
    a.dec(ecx)?;
    a.jnz(top)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_loop_gives_up_its_turn() {
    let t = translated(&[("countdown", countdown as Snippet)], &[], &options()).unwrap();
    let mut w = Runner::own_memory(&t);
    w.set_countdown(1000);
    let mem = Memory::reserve();
    w.call(&mut record_for(&mem), TEXT);
    assert_eq!(w.store.data().yields, 10);
}

fn caller(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.call(u64::from(TEXT) + 0x10)?;
    a.ret()?;
    Ok(())
}

fn hooked(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(eax, 7)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_hooked_function_reaches_the_host() {
    let t = translated(&[("caller", caller as Snippet), ("hooked", hooked)], &[TEXT + 0x10], &options()).unwrap();
    assert_eq!(t.hooked.len(), 1);
    let mut w = Runner::own_memory(&t);
    let mem = Memory::reserve();
    w.call(&mut record_for(&mem), TEXT);
    assert_eq!(w.store.data().hooked, [0]);
    let mut cpu = record_for(&mem);
    w.enter(&mut cpu, t.hooked[0].1);
    assert_eq!(cpu.r[EAX], 7, "the original stays callable");
}

fn big(a: &mut CodeAssembler) -> Result<(), IcedError> {
    for _ in 0..20 {
        a.add(eax, ebx)?;
        a.xor(ebx, ecx)?;
    }
    a.ret()?;
    Ok(())
}

#[test]
fn too_many_locals_is_an_error_that_names_the_function() {
    let e = translated(&[("big", big as Snippet)], &[], &Options { max_locals: 10, ..options() });
    assert!(matches!(e, Err(Error::TooManyLocals { addr: 0x401000, locals }) if locals > 10));
}

/// `switch (eax) { 0 => eax = 1, 1 => eax = 2, 2 => eax = 0 }`, then a loop adding 3 to it: the
/// `cmp` at 0x401000, the table at 0x40102c. A search after the table can jump into the loop.
#[rustfmt::skip]
const SWITCH_THEN_LOOP: [u8; 56] = [
    0x83, 0xf8, 0x02,                           // cmp eax,2
    0x77, 0x1c,                                 // ja after
    0xff, 0x24, 0x85, 0x2c, 0x10, 0x40, 0x00,   // jmp [eax*4+0x40102c]
    0xb8, 0x01, 0x00, 0x00, 0x00, 0xeb, 0x0e,   // eax = 1; jmp after
    0xb8, 0x02, 0x00, 0x00, 0x00, 0xeb, 0x07,   // eax = 2; jmp after
    0xb8, 0x00, 0x00, 0x00, 0x00, 0xeb, 0x00,   // eax = 0; jmp after
    0xb9, 0x03, 0x00, 0x00, 0x00,               // after: mov ecx,3
    0x40,                                       // top: inc eax
    0x49,                                       // dec ecx
    0x75, 0xfc,                                 // jnz top
    0xc3, 0x90,                                 // ret
    0x0c, 0x10, 0x40, 0x00, 0x13, 0x10, 0x40, 0x00, 0x1a, 0x10, 0x40, 0x00,
];

fn switch_then_loop(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.db(&SWITCH_THEN_LOOP)
}

/// Rewrites the switch's bound (never run here).
fn patches_the_bound(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(byte_ptr(u64::from(TEXT) + 2), 2)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_proven_table_before_a_loop_nests() {
    let t = translated(&[("switch", switch_then_loop as Snippet)], &[], &options()).unwrap();
    assert_eq!(t.report.proven, 1);
    assert!(t.report.tangled.is_empty(), "{:x?}", t.report.tangled);
}

#[test]
fn a_rewritten_range_check_keeps_the_search() {
    let t = translated(&[("switch", switch_then_loop as Snippet), ("patch", patches_the_bound)], &[], &options()).unwrap();
    assert!(t.report.tangled.contains(&TEXT), "the search must stay: {:x?}", t.report.tangled);
}

#[test]
fn the_switch_runs_alike() {
    let g = Guest::new(&[("switch", switch_then_loop as Snippet)]);
    for n in [0, 1, 2, 3, 100] {
        g.call(0, &[n]);
    }
}

fn long(a: &mut CodeAssembler) -> Result<(), IcedError> {
    for _ in 0..5_000 {
        a.inc(eax)?;
    }
    a.ret()?;
    Ok(())
}

#[test]
fn a_long_function_translates_from_a_small_stack() {
    let worker = std::thread::Builder::new().stack_size(1 << 20).spawn(|| translated(&[("long", long as Snippet)], &[], &options()).map(|t| t.report.max_locals)).unwrap();
    assert!(worker.join().unwrap().is_ok());
}

#[test]
fn the_report_gives_each_functions_locals() {
    let t = translated(&[("big", big as Snippet), ("hooked", hooked)], &[], &options()).unwrap();
    assert_eq!(t.report.locals.len(), 2);
    assert_eq!(t.report.locals[&TEXT], t.report.max_locals);
    let second = *t.report.locals.keys().nth(1).unwrap();
    assert!(t.report.locals[&TEXT] > t.report.locals[&second]);
}

/// Rewrites where the switch's table is (never run here).
fn patches_the_table(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(dword_ptr(u64::from(TEXT) + 8), TEXT + 0x2c)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_rewritten_table_address_keeps_the_search() {
    let t = translated(&[("switch", switch_then_loop as Snippet), ("patch", patches_the_table)], &[], &options()).unwrap();
    assert!(t.report.tangled.contains(&TEXT), "the search must stay: {:x?}", t.report.tangled);
}

/// Two ways into one loop, so its blocks cannot nest and the fallback loop runs them:
/// `f(side, count)` adds 1 at `a` and 100 at `b`, starting at `b` when `side` is not 0.
fn two_entries(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut at_a = a.create_label();
    let mut at_b = a.create_label();
    let mut out = a.create_label();
    a.mov(ecx, dword_ptr(esp + 8))?;
    a.xor(edx, edx)?;
    a.cmp(dword_ptr(esp + 4), 0)?;
    a.jne(at_b)?;
    a.set_label(&mut at_a)?;
    a.add(edx, 1)?;
    a.dec(ecx)?;
    a.jz(out)?;
    a.set_label(&mut at_b)?;
    a.add(edx, 100)?;
    a.dec(ecx)?;
    a.jnz(at_a)?;
    a.set_label(&mut out)?;
    a.mov(eax, edx)?;
    a.ret()?;
    Ok(())
}

#[test]
fn a_loop_with_two_entries_runs_alike() {
    let snippets = [("two", two_entries as Snippet)];
    let report = translated(&snippets, &[], &options()).unwrap().report;
    assert_eq!(report.tangled, [TEXT]);
    assert_eq!(report.switches[&TEXT], [2], "a switch for the loop's two ways in, not for the whole function");
    let g = Guest::new(&snippets);
    for (side, count, want) in [(0, 1, 1), (0, 4, 202), (1, 1, 100), (1, 4, 202)] {
        assert_eq!(g.call(0, &[side, count]).r[EAX], want);
    }
}

/// Memory through a register, with and without a displacement.
fn through_a_register(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(esi, dword_ptr(esp + 4))?;
    a.mov(eax, dword_ptr(esi))?;
    a.add(eax, dword_ptr(esi + 4))?;
    a.mov(dword_ptr(esi + 8), eax)?;
    a.mov(dword_ptr(esi), edx)?;
    a.ret()?;
    Ok(())
}

#[test]
fn addresses_in_registers_work_at_the_shipped_guest_base() {
    let (image, ranges) = assemble(&[("through", through_a_register as Snippet)]);
    let g = Guest::from_image_at(image, ranges, fcop::rt::layout::GUEST_BASE);
    g.mem.wr32(SCRATCH, 5);
    g.mem.wr32(SCRATCH + 4, 7);
    assert_eq!(g.call(0, &[SCRATCH]).r[EAX], 12);
    assert_eq!(g.mem.rd32(SCRATCH + 8), 12);
}

#[test]
fn the_slot_table_lists_every_function_and_the_hooked_originals() {
    let t = translated(&[("a", store as Snippet), ("b", store as Snippet)], &[], &options()).unwrap();
    let w: Vec<u32> = slot_table(&t).chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(w[0], t.foreign_slot);
    assert_eq!(w[1] as usize, t.slots.len());
    for (k, (&address, &slot)) in t.slots.iter().enumerate() {
        assert_eq!(w[2 + 2 * k..4 + 2 * k], [address, slot]);
    }
    assert_eq!(w[2 + 2 * t.slots.len()] as usize, t.hooked.len());
}

/// A loop inside another one that has two ways in: `f(side, count)` adds 1 at `a` and 100 at
/// `b` (starting at `b` when `side` is not 0), and after each `a` ten 1000s in a loop of its own.
fn a_loop_within_two_entries(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut at_a = a.create_label();
    let mut at_b = a.create_label();
    let mut inner = a.create_label();
    let mut out = a.create_label();
    a.mov(ecx, dword_ptr(esp + 8))?;
    a.xor(edx, edx)?;
    a.cmp(dword_ptr(esp + 4), 0)?;
    a.jne(at_b)?;
    a.set_label(&mut at_a)?;
    a.add(edx, 1)?;
    a.mov(eax, 10)?;
    a.set_label(&mut inner)?;
    a.add(edx, 1000)?;
    a.dec(eax)?;
    a.jnz(inner)?;
    a.dec(ecx)?;
    a.jz(out)?;
    a.set_label(&mut at_b)?;
    a.add(edx, 100)?;
    a.dec(ecx)?;
    a.jnz(at_a)?;
    a.set_label(&mut out)?;
    a.mov(eax, edx)?;
    a.ret()?;
    Ok(())
}

#[test]
fn only_the_loop_with_several_ways_in_is_switched() {
    let snippets = [("within", a_loop_within_two_entries as Snippet)];
    let report = translated(&snippets, &[], &options()).unwrap().report;
    assert_eq!(report.switches[&TEXT], [2], "the inner loop stays a loop");
    let g = Guest::new(&snippets);
    for (side, count, want) in [(0, 1, 10_001), (0, 4, 20_202), (1, 1, 100), (1, 4, 20_202)] {
        assert_eq!(g.call(0, &[side, count]).r[EAX], want);
    }
}
