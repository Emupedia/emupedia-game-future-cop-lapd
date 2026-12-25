//! Runs a translated module in wasmi. Its linear memory is the guest's own memory (guest base
//! 0), so the machine code and the module work on the same bytes; or a memory of its own.

use fcop::rt::{self, Cpu, Memory};
use fcop::translate::Translated;
use std::collections::HashMap;
use wasmi::{Caller, Config, Engine, Global, Linker, MemoryType, Module, Mutability, Nullable, Ref, RefType, Store, Table, TableType, TypedFunc, Val};

/// The module's memory: room for the guest at the shipped base and what the tests use there.
const BYTES: usize = fcop::rt::layout::GUEST_BASE as usize + (32 << 20);
/// Where the harness keeps the CPU record and the runtime's two words in linear memory: at its
/// top, past everything a test's guest uses.
const CPU_AT: u32 = BYTES as u32 - 0x1000;
const POLL_AT: u32 = BYTES as u32 - 16;
const COUNTDOWN_AT: u32 = BYTES as u32 - 12;
const PAGES: u32 = (BYTES >> 16) as u32;

pub struct State {
    /// the host address of the module's linear memory
    base: usize,
    slots: HashMap<u32, u32>,
    foreign: u32,
    /// what `rt_yield` puts back into the countdown word
    refill: u32,
    pub yields: u32,
    /// the indices `rt_hook` was called with
    pub hooked: Vec<u32>,
    memory: Option<wasmi::Memory>,
}

pub struct Runner {
    pub store: Store<State>,
    enter: TypedFunc<(i32, i32), ()>,
    memory: wasmi::Memory,
    pub guest_base: u32,
}

fn cpu(c: &Caller<'_, State>, at: i32) -> *mut Cpu {
    (c.data().base + at as u32 as usize) as *mut Cpu
}

impl Runner {
    /// The module on the guest's memory. Call before writing into it: the engine clears it.
    pub fn shared(mem: &Memory, t: &Translated) -> Runner {
        mem.map(0, BYTES as u32);
        let base = mem.slice(0, 1).as_mut_ptr();
        let buffer: &'static mut [u8] = unsafe { std::slice::from_raw_parts_mut(base, BYTES) };
        Runner::new(t, move |store| wasmi::Memory::new_static(store, MemoryType::new(PAGES, Some(PAGES)), buffer).expect("memory"))
    }

    /// The module on a memory of its own.
    pub fn own_memory(t: &Translated) -> Runner {
        Runner::new(t, |store| wasmi::Memory::new(store, MemoryType::new(PAGES, Some(PAGES))).expect("memory"))
    }

    fn new(t: &Translated, memory: impl FnOnce(&mut Store<State>) -> wasmi::Memory) -> Runner {
        let mut config = Config::default();
        config.wasm_tail_call(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, &t.wasm[..]).unwrap_or_else(|e| panic!("module refused: {e}"));
        let state = State { base: 0, slots: t.slots.iter().map(|(&a, &s)| (a, s)).collect(), foreign: t.foreign_slot, refill: 1 << 30, yields: 0, hooked: Vec::new(), memory: None };
        let mut store = Store::new(&engine, state);
        let memory = memory(&mut store);
        store.data_mut().base = memory.data_mut(&mut store).as_mut_ptr() as usize;
        store.data_mut().memory = Some(memory);
        let mut l: Linker<State> = Linker::new(&engine);
        let slots = t.foreign_slot + 1;
        let table = Table::new(&mut store, TableType::new(RefType::Func, slots, Some(slots)), Ref::Func(Nullable::Null)).expect("table");
        l.define("env", "memory", memory).unwrap();
        l.define("env", "__indirect_function_table", table).unwrap();
        for (name, at) in [("rt_poll", POLL_AT), ("rt_countdown", COUNTDOWN_AT)] {
            let g = Global::new(&mut store, Val::I32(at as i32), Mutability::Const);
            l.define("env", name, g).unwrap();
        }
        l.func_wrap("env", "rt_lookup", |mut c: Caller<'_, State>, at: i32, addr: i32| -> i32 {
            let addr = addr as u32;
            match c.data_mut().slots.get(&addr) {
                Some(&slot) => slot as i32,
                None => {
                    unsafe { (*cpu(&c, at)).foreign = addr };
                    c.data().foreign as i32
                }
            }
        })
        .unwrap();
        l.func_wrap("env", "rt_foreign", |c: Caller<'_, State>, at: i32| rt::rt_foreign(cpu(&c, at))).unwrap();
        l.func_wrap("env", "rt_unimpl", |c: Caller<'_, State>, at: i32, a: i32| rt::rt_unimpl(cpu(&c, at), a as u32)).unwrap();
        l.func_wrap("env", "rt_trap", |c: Caller<'_, State>, at: i32, a: i32, kind: i32| rt::rt_trap(cpu(&c, at), a as u32, kind as u32)).unwrap();
        l.func_wrap("env", "rt_string", |c: Caller<'_, State>, at: i32, op: i32| rt::rt_string(cpu(&c, at), op as u32)).unwrap();
        l.func_wrap("env", "rt_cpuid", |c: Caller<'_, State>, at: i32| rt::rt_cpuid(cpu(&c, at))).unwrap();
        l.func_wrap("env", "rt_rdtsc", |c: Caller<'_, State>, at: i32| rt::rt_rdtsc(cpu(&c, at))).unwrap();
        l.func_wrap("env", "rt_x87", |c: Caller<'_, State>, at: i32, op: i32, addr: i32| rt::rt_x87(cpu(&c, at), op as u32, addr as u32)).unwrap();
        l.func_wrap("env", "rt_yield", |mut c: Caller<'_, State>, at: i32| {
            c.data_mut().yields += 1;
            let refill = c.data().refill;
            let memory = c.data().memory.unwrap();
            memory.data_mut(&mut c)[COUNTDOWN_AT as usize..][..4].copy_from_slice(&refill.to_le_bytes());
            rt::rt_yield(cpu(&c, at));
        })
        .unwrap();
        l.func_wrap("env", "rt_fpu_round", |_: Caller<'_, State>, op: i32, x: f64, y: f64, cw: i32| -> f64 { rt::rt_fpu_round(op as u32, x, y, cw as u32) }).unwrap();
        l.func_wrap("env", "rt_hook", |mut c: Caller<'_, State>, _: i32, index: i32| c.data_mut().hooked.push(index as u32)).unwrap();
        let instance = l.instantiate_and_start(&mut store, &module).unwrap_or_else(|e| panic!("instantiate: {e}"));
        let enter = instance.get_typed_func::<(i32, i32), ()>(&store, "enter").unwrap();
        let mut runner = Runner { store, enter, memory, guest_base: t.guest_base };
        runner.set_countdown(1 << 30);
        runner
    }

    pub fn set_countdown(&mut self, n: u32) {
        self.store.data_mut().refill = n;
        self.memory.data_mut(&mut self.store)[COUNTDOWN_AT as usize..][..4].copy_from_slice(&n.to_le_bytes());
    }

    /// Put `bytes` at linear address `at`.
    pub fn write(&mut self, at: u32, bytes: &[u8]) {
        self.memory.data_mut(&mut self.store)[at as usize..][..bytes.len()].copy_from_slice(bytes);
    }

    pub fn bytes(&self) -> &[u8] {
        self.memory.data(&self.store)
    }

    /// Run the function in table slot `slot` on `state` (its `mem` is left as it was).
    pub fn enter(&mut self, state: &mut Cpu, slot: u32) {
        let base = self.store.data().base;
        let shared = (base + CPU_AT as usize) as *mut Cpu;
        let mem = state.mem;
        unsafe {
            std::ptr::copy_nonoverlapping(state as *const Cpu, shared, 1);
            // the helpers reach guest memory through the record
            (*shared).mem = (base + self.guest_base as usize) as *mut u8;
        }
        self.enter.call(&mut self.store, (CPU_AT as i32, slot as i32)).unwrap_or_else(|e| panic!("wasm trap: {e}"));
        unsafe { std::ptr::copy_nonoverlapping(shared as *const Cpu, state as *mut Cpu, 1) };
        state.mem = mem;
    }

    pub fn call(&mut self, state: &mut Cpu, addr: u32) {
        let slot = self.store.data().slots[&addr];
        self.enter(state, slot);
    }
}
