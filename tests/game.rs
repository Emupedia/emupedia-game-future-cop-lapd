//! The whole game translated (`FCOP_EXE`, read only), and its functions run from random states
//! both as machine code and as the module (in wasmi). Nothing starts the game: one function at
//! a time on made-up memory. A run that leaves memory or runs out of fuel is not compared; one
//! that leaves the recompiled code or traps must do so in the machine code too; a trap only a
//! module can have (a bad jump, a wrong signature) fails. `ONLY=<hex address>` one function,
//! `SEED=<n>` other values.
#![cfg(feature = "translate")]

mod common;

use common::state;
use fcop::discover::{Code, Program};
use fcop::image::{Image, load_functions};
use fcop::jit::compile;
use fcop::rt::{self, Cpu, ESP, Memory};
use fcop::smc::Smc;
use fcop::translate::{Options, Translated, translate};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use wasmi::{Caller, Config, Engine, Error, Global, Linker, MemoryType, Module, Mutability, Nullable, Ref, RefType, Store, Table, TableType, TrapCode, TypedFunc, Val};

const LIMIT: u32 = 32 << 20;
/// restored before every run: everything a stray pointer is likely to reach
const RESTORED: u32 = 8 << 20;
const ARENA: u32 = 0x0060_0000;
const ARENA_LEN: u32 = 0x0010_0000;
const STACK_HI: u32 = 0x0020_0000;
const CPU_AT: u32 = 0x0180_0000;
const POLL_AT: u32 = 0x0180_1000;
const COUNTDOWN_AT: u32 = 0x0180_1004;
const RET_MAGIC: u32 = 0x7ffe_0000;
const FUEL: u64 = 200_000;
const TRIALS: usize = 12;
/// ends the machine code must share
const LEFT: &str = "left the recompiled code";
const TRAPPED: &str = "int3 or other trap in the game's code";

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// what registers, arguments and memory hold: mostly pointers into the arena
    fn word(&mut self) -> u32 {
        match self.next() % 10 {
            0..=5 => ARENA + (self.next() as u32 % (ARENA_LEN - 0x1000) & !3),
            6 | 7 => (self.next() % 16) as u32,
            8 => ((self.next() % 2000) as f32 / 8.0 - 125.0).to_bits(),
            _ => self.next() as u32,
        }
    }
}

/// The machine code left the recompiled code: stop it there.
static EVENT: AtomicBool = AtomicBool::new(false);
fn on_event(cpu: &mut Cpu, _: rt::Event) {
    cpu.stop = 1;
    EVENT.store(true, Ordering::Relaxed);
}

struct State {
    base: usize,
    slots: HashMap<u32, u32>,
}

fn cpu(c: &Caller<'_, State>, at: i32) -> *mut Cpu {
    (c.data().base + at as u32 as usize) as *mut Cpu
}

fn ends(why: &str) -> Error {
    Error::new(why.to_string())
}

/// The module with helpers that end a run instead of leaving the recompiled code or memory.
fn strict(mem: &Memory, t: &Translated) -> (Store<State>, TypedFunc<(i32, i32), ()>, wasmi::Memory) {
    let base = mem.slice(0, 1).as_mut_ptr();
    let buffer: &'static mut [u8] = unsafe { std::slice::from_raw_parts_mut(base, LIMIT as usize) };
    let mut config = Config::default();
    config.wasm_tail_call(true);
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, &t.wasm[..]).unwrap_or_else(|e| panic!("module refused: {e}"));
    let mut store = Store::new(&engine, State { base: base as usize, slots: t.slots.iter().map(|(&a, &s)| (a, s)).collect() });
    let pages = LIMIT >> 16;
    let memory = wasmi::Memory::new_static(&mut store, MemoryType::new(pages, Some(pages)), buffer).expect("memory");
    let slots = t.foreign_slot + 1;
    let table = Table::new(&mut store, TableType::new(RefType::Func, slots, Some(slots)), Ref::Func(Nullable::Null)).expect("table");
    let mut l: Linker<State> = Linker::new(&engine);
    l.define("env", "memory", memory).unwrap();
    l.define("env", "__indirect_function_table", table).unwrap();
    for (name, at) in [("rt_poll", POLL_AT), ("rt_countdown", COUNTDOWN_AT)] {
        let g = Global::new(&mut store, Val::I32(at as i32), Mutability::Const);
        l.define("env", name, g).unwrap();
    }
    l.func_wrap("env", "rt_lookup", |c: Caller<'_, State>, _: i32, addr: i32| -> Result<i32, Error> { c.data().slots.get(&(addr as u32)).map(|&s| s as i32).ok_or_else(|| ends(LEFT)) }).unwrap();
    l.func_wrap("env", "rt_foreign", |_: Caller<'_, State>, _: i32| -> Result<(), Error> { Err(ends(LEFT)) }).unwrap();
    l.func_wrap("env", "rt_unimpl", |_: Caller<'_, State>, _: i32, _: i32| -> Result<(), Error> { Err(ends("unimplemented instruction")) }).unwrap();
    l.func_wrap("env", "rt_trap", |_: Caller<'_, State>, _: i32, _: i32, _: i32| -> Result<(), Error> { Err(ends(TRAPPED)) }).unwrap();
    l.func_wrap("env", "rt_rdtsc", |_: Caller<'_, State>, _: i32| -> Result<(), Error> { Err(ends("reads the CPU's clock")) }).unwrap();
    l.func_wrap("env", "rt_hook", |_: Caller<'_, State>, _: i32, _: i32| -> Result<(), Error> { Err(ends("hook")) }).unwrap();
    l.func_wrap("env", "rt_cpuid", |c: Caller<'_, State>, at: i32| rt::rt_cpuid(cpu(&c, at))).unwrap();
    l.func_wrap("env", "rt_yield", |_: Caller<'_, State>, _: i32| {}).unwrap();
    l.func_wrap("env", "rt_x87", |c: Caller<'_, State>, at: i32, op: i32, addr: i32| -> Result<(), Error> {
        if addr as u32 >= LIMIT - 128 {
            return Err(ends("helper address out of range"));
        }
        rt::rt_x87(cpu(&c, at), op as u32, addr as u32);
        Ok(())
    })
    .unwrap();
    l.func_wrap("env", "rt_string", |c: Caller<'_, State>, at: i32, op: i32| -> Result<(), Error> {
        let p = cpu(&c, at);
        let (r, df) = unsafe { ((*p).r, (*p).df) };
        let size = i64::from((op >> 4) & 15);
        let count = if op >> 8 != 0 { i64::from(r[1]) } else { 1 };
        for start in [i64::from(r[6]), i64::from(r[7])] {
            let end = if df != 0 { start - count * size } else { start + count * size };
            if count > 0x10000 || start.min(end) < 0 || start.max(end) >= i64::from(LIMIT - 16) {
                return Err(ends("helper address out of range"));
            }
        }
        rt::rt_string(p, op as u32);
        Ok(())
    })
    .unwrap();
    l.func_wrap("env", "rt_fpu_round", |_: Caller<'_, State>, op: i32, x: f64, y: f64, cw: i32| -> f64 { rt::rt_fpu_round(op as u32, x, y, cw as u32) }).unwrap();
    let instance = l.instantiate_and_start(&mut store, &module).unwrap_or_else(|e| panic!("instantiate: {e}"));
    let enter = instance.get_typed_func::<(i32, i32), ()>(&store, "enter").unwrap();
    (store, enter, memory)
}

#[test]
#[ignore = "needs the game: FCOP_EXE=<FCopLAPD.exe>"]
fn the_whole_game_runs_alike() {
    let exe = std::env::var_os("FCOP_EXE").expect("FCOP_EXE: the US FCopLAPD.exe");
    let img = Image::load(Path::new(&exe)).expect("the game's EXE");
    let ranges = load_functions();
    let mut code = Code::new(&img);
    let prog = Program::build(&mut code, &ranges);
    let smc = Smc::find(&prog, &mut code);
    rt::set_handler(on_event);
    let c = compile(&prog, &smc, &mut code, &[]);
    let t = translate(&prog, &smc, &mut code, &[], &Options { guest_base: 0, table_base: 0, ..Default::default() }).unwrap_or_else(|e| panic!("translate: {e}"));
    let r = &t.report;
    println!("{} functions, {} instructions; module {:.1} MB; most locals {}; jump tables {}, proven {}; {} functions cannot nest", r.functions, r.instructions, t.wasm.len() as f64 / 1e6, r.max_locals, r.tables, r.proven, r.tangled.len());
    assert!(r.missing.is_empty(), "not supported: {:?}", r.missing);

    let mem = Memory::reserve();
    mem.map(0, LIMIT);
    let (mut store, enter, _memory) = strict(&mem, &t);
    for s in &img.sections {
        let bytes = img.read(s.va, s.vsize.max(s.rsize) as usize).unwrap();
        assert!(s.va >= STACK_HI && s.va + (bytes.len() as u32) <= ARENA, "section at {:#x}", s.va);
        mem.slice(s.va, bytes.len()).copy_from_slice(&bytes);
    }
    let mut rng = Rng(0x0bad_5eed_1234_5678);
    let arena: Vec<u8> = (0..ARENA_LEN / 4).flat_map(|_| rng.word().to_le_bytes()).collect();
    mem.slice(ARENA, arena.len()).copy_from_slice(&arena);
    let pristine = mem.slice(0, RESTORED as usize).to_vec();
    // when rechecking a difference, all of memory before each of the two runs
    let full = std::cell::Cell::new(false);
    let restore = || {
        if full.get() {
            mem.slice(0, LIMIT as usize).fill(0);
        }
        mem.slice(0, pristine.len()).copy_from_slice(&pristine);
    };

    let seed: u64 = std::env::var("SEED").ok().and_then(|s| s.parse::<u64>().ok()).map_or(0, |n| n.wrapping_mul(0x2545_f491_4f6c_dd1d));
    let only: Option<u32> = std::env::var("ONLY").ok().map(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).expect("ONLY"));
    let mut ended: BTreeMap<String, usize> = BTreeMap::new();
    let (mut compared, mut differ) = (0usize, Vec::new());
    let mut covered = BTreeSet::new();
    for &addr in prog.fns.keys().filter(|&&a| only.is_none_or(|f| f == a)) {
        for trial in 0..TRIALS {
            // the same values for a function and trial whatever ran before
            let mut rng = Rng(0x9e37_79b9_7f4a_7c15u64.wrapping_mul(u64::from(addr) * 64 + trial as u64 + 1) ^ seed);
            let mut r = [0u32; 8].map(|_| rng.word());
            let args: Vec<u32> = (0..16).map(|_| rng.word()).collect();
            let st: [f64; 8] = [0; 8].map(|_| (rng.next() % 4001) as f64 / 16.0 - 125.0);
            let mut setup = || {
                restore();
                let mut cpu = Cpu::new(&mem);
                let mut top = STACK_HI - 0x100;
                for &v in args.iter().rev() {
                    top -= 4;
                    mem.wr32(top, v);
                }
                top -= 4;
                mem.wr32(top, RET_MAGIC);
                r[ESP] = top;
                cpu.r = r;
                cpu.st = st;
                cpu
            };
            // None: the module's run ended early. Some(None): alike. Some(Some): how they differ.
            let mut once = |ended: &mut BTreeMap<String, usize>| -> Option<Option<String>> {
                let mut first = setup();
                let shared = mem.slice(CPU_AT, size_of::<Cpu>()).as_mut_ptr().cast::<Cpu>();
                unsafe { std::ptr::copy_nonoverlapping(&first as *const Cpu, shared, 1) };
                mem.wr32(COUNTDOWN_AT, 1 << 30);
                store.set_fuel(FUEL).unwrap();
                if let Err(e) = enter.call(&mut store, (CPU_AT as i32, t.slots[&addr] as i32)) {
                    let why = e.as_trap_code().map(|c| format!("{c:?}")).unwrap_or_else(|| e.to_string());
                    // only a fault of the writer's or the lifter's ends a module like this
                    if matches!(e.as_trap_code(), Some(TrapCode::UnreachableCodeReached | TrapCode::IndirectCallToNull | TrapCode::BadSignature | TrapCode::IntegerDivisionByZero | TrapCode::IntegerOverflow)) {
                        return Some(Some(format!("the module trapped: {why}")));
                    }
                    *ended.entry(why.clone()).or_default() += 1;
                    if why == LEFT || why == TRAPPED {
                        let mut second = setup();
                        EVENT.store(false, Ordering::Relaxed);
                        c.call(&mut second, addr);
                        if !EVENT.load(Ordering::Relaxed) {
                            return Some(Some(format!("the module ended ({why}) where the machine code went on")));
                        }
                    }
                    return None;
                }
                unsafe { std::ptr::copy_nonoverlapping(shared as *const Cpu, &mut first as *mut Cpu, 1) };
                let after = mem.slice(0, RESTORED as usize).to_vec();
                let mut second = setup();
                EVENT.store(false, Ordering::Relaxed);
                c.call(&mut second, addr);
                let left = EVENT.load(Ordering::Relaxed);
                let same = mem.slice(0, RESTORED as usize) == &after[..];
                Some((left || state(&first) != state(&second) || !same).then(|| format!("machine code {:x?}\n  module       {:x?}\n  memory differs: {}; machine code left the recompiled code: {left}", state(&second), state(&first), !same)))
            };
            full.set(false);
            let Some(mut outcome) = once(&mut ended) else { continue };
            if outcome.is_some() {
                // a stray write outside the restored memory shows as a difference: rule it out
                full.set(true);
                // a rerun that ends early does not take back a difference already seen
                if let Some(again) = once(&mut ended) {
                    outcome = again;
                }
            }
            compared += 1;
            covered.insert(addr);
            if let Some(what) = outcome {
                differ.push((addr, what));
                break;
            }
        }
    }
    println!("{compared} runs compared in {} of {} functions; {} differ", covered.len(), prog.fns.len(), differ.len());
    println!("runs that ended early (not compared): {ended:?}");
    for (a, what) in differ.iter().take(12) {
        println!("differs: {a:#x} {}\n  {what}", prog.fns[a].name);
    }
    assert!(differ.is_empty(), "differ: {:x?}", differ.iter().map(|d| d.0).collect::<Vec<_>>());
    assert!(only.is_some() || covered.len() >= 1300, "only {} functions compared", covered.len());
}
