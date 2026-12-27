//! The tool that writes the game's code as WebAssembly (the `translate` feature): the whole
//! program lifted for the browser's target, where pointers are 32 bits and the guest lives in
//! linear memory.
//!
//! What the code calls is named, not linked: external names say which helper, which guest
//! function or which word of the runtime is meant, and the module writer turns them into its
//! imports and table slots.

mod emit;
mod module;
pub mod shape;

use crate::discover::{Code, Program};
use crate::lift::{GuestMemory, Lifter, Refs};
use crate::rt::layout::{GAME_TABLE_BASE, GUEST_BASE};
use crate::smc::Smc;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::immediates::Imm64;
use cranelift_codegen::ir::types::{F64, I32};
use cranelift_codegen::ir::{self, AbiParam, ExtFuncData, ExternalName, FuncRef, GlobalValue, GlobalValueData, InstBuilder, Signature, Type, UserExternalName, UserFuncName};
use cranelift_codegen::isa::{self, CallConv};
use cranelift_codegen::settings;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use std::collections::BTreeMap;

pub struct Options {
    /// where guest address 0 sits in linear memory
    pub guest_base: u32,
    /// the first table slot of the translated functions
    pub table_base: u32,
    /// run Cranelift's optimize pass before writing
    pub optimize: bool,
    /// the most locals a function may have (the browser's engine refuses more than 50,000)
    pub max_locals: usize,
}

impl Default for Options {
    fn default() -> Options {
        Options { guest_base: GUEST_BASE, table_base: GAME_TABLE_BASE, optimize: true, max_locals: 50_000 }
    }
}

/// The host helpers the code calls, in the order of their external names (namespace 0).
pub const HELPERS: [&str; 11] = ["rt_lookup", "rt_foreign", "rt_unimpl", "rt_trap", "rt_string", "rt_cpuid", "rt_rdtsc", "rt_x87", "rt_yield", "rt_fpu_round", "rt_hook"];

/// Each helper's parameters and result, in the same order, as the runtime exports them.
pub const HELPER_TYPES: [(&[Type], Option<Type>); 11] = [
    (&[I32, I32], Some(I32)),
    (&[I32], None),
    (&[I32, I32], None),
    (&[I32, I32, I32], None),
    (&[I32, I32], None),
    (&[I32], None),
    (&[I32], None),
    (&[I32, I32, I32], None),
    (&[I32], None),
    (&[I32, F64, F64, I32], Some(F64)),
    (&[I32, I32], None),
];

/// External name namespaces: a helper (its number in `HELPERS`), a guest function (its
/// position in `Lifted::funcs`), a word of the runtime (`DATA_POLL`, `DATA_COUNTDOWN`).
pub const NS_HELPER: u32 = 0;
pub const NS_GUEST: u32 = 1;
pub const NS_DATA: u32 = 2;
/// nonzero while a guest thread waits for its turn (`rt::POLL`)
pub const DATA_POLL: u32 = 0;
/// taken down at every loop head; at zero the thread gives up its turn
pub const DATA_COUNTDOWN: u32 = 1;

/// The lifted program.
pub struct Lifted {
    /// in table order: the guest functions by address (a hooked one's place holds its stub),
    /// the hooked originals, the stub for calls that leave the recompiled code
    pub funcs: Vec<ir::Function>,
    /// guest address -> position in `funcs`
    pub slot_of: BTreeMap<u32, u32>,
    /// the hooked functions in address order: (address, position of the original)
    pub hooked: Vec<(u32, u32)>,
    /// position of the outside-call stub
    pub foreign: u32,
    pub missing: BTreeMap<String, usize>,
}

/// The signature of a guest function: the CPU record's address.
pub fn guest_signature() -> Signature {
    let mut s = Signature::new(CallConv::Tail);
    s.params.push(AbiParam::new(I32));
    s
}

fn import(func: &mut ir::Function, namespace: u32, index: u32, signature: Signature) -> FuncRef {
    let name = func.declare_imported_user_function(UserExternalName { namespace, index });
    let signature = func.import_signature(signature);
    func.import_function(ExtFuncData { name: ExternalName::user(name), signature, colocated: false, patchable: false })
}

fn helper(func: &mut ir::Function, name: &str) -> FuncRef {
    let index = HELPERS.iter().position(|&h| h == name).expect("a helper");
    let (params, result) = HELPER_TYPES[index];
    let mut s = Signature::new(CallConv::SystemV);
    s.params.extend(params.iter().map(|&t| AbiParam::new(t)));
    s.returns.extend(result.map(AbiParam::new));
    import(func, NS_HELPER, index as u32, s)
}

fn word(func: &mut ir::Function, index: u32) -> GlobalValue {
    let name = func.declare_imported_user_function(UserExternalName { namespace: NS_DATA, index });
    func.create_global_value(GlobalValueData::Symbol { name: ExternalName::user(name), offset: Imm64::new(0), colocated: false, tls: false })
}

fn empty_function(position: u32) -> ir::Function {
    ir::Function::with_name_signature(UserFuncName::user(NS_GUEST, position), guest_signature())
}

/// A function that only calls a helper: `name(cpu)` or `name(cpu, argument)`.
fn stub(position: u32, name: &str, argument: Option<u32>, fctx: &mut FunctionBuilderContext, cfg: cranelift_codegen::isa::TargetFrontendConfig) -> ir::Function {
    let mut func = empty_function(position);
    let mut b = FunctionBuilder::new(&mut func, fctx);
    let f = helper(b.func, name);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    let cpu = b.block_params(block)[0];
    match argument {
        Some(a) => {
            let a = b.ins().iconst(I32, a as i64);
            b.ins().call(f, &[cpu, a]);
        }
        None => {
            b.ins().call(f, &[cpu]);
        }
    }
    b.ins().return_(&[]);
    b.seal_all_blocks();
    b.finalize(cfg);
    func
}

/// The 32-bit target the code is made for (also the one its optimize pass runs with).
pub fn target() -> isa::OwnedTargetIsa {
    let mut flags = settings::builder();
    settings::Configurable::set(&mut flags, "opt_level", "speed").expect("flag");
    isa::lookup_by_name("pulley32").expect("the pulley target").finish(settings::Flags::new(flags)).expect("settings")
}

/// Lift every function; `hooks` are the functions the host replaces.
pub fn lift_program(prog: &Program, smc: &Smc, code: &mut Code, hooks: &[u32], opts: &Options) -> Lifted {
    let cfg = target().frontend_config();
    let slot_of: BTreeMap<u32, u32> = prog.fns.keys().enumerate().map(|(k, &a)| (a, k as u32)).collect();
    let mut hooked_at: Vec<u32> = hooks.to_vec();
    hooked_at.sort_unstable();
    hooked_at.dedup();
    hooked_at.retain(|a| {
        let known = slot_of.contains_key(a);
        if !known {
            eprintln!("warn: hook at {a:#x}: no function there");
        }
        known
    });
    let n = slot_of.len() as u32;
    let hooked: Vec<(u32, u32)> = hooked_at.iter().enumerate().map(|(h, &a)| (a, n + h as u32)).collect();
    let foreign = n + hooked.len() as u32;

    let mut fctx = FunctionBuilderContext::new();
    let mut funcs: Vec<ir::Function> = (0..=foreign).map(empty_function).collect();
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    for (&addr, f) in &prog.fns {
        let at = match hooked.binary_search_by_key(&addr, |h| h.0) {
            Ok(h) => hooked[h].1,
            Err(_) => slot_of[&addr],
        };
        let mut func = empty_function(at);
        let mut b = FunctionBuilder::new(&mut func, &mut fctx);
        let refs = Refs {
            lookup: helper(b.func, "rt_lookup"),
            unimpl: helper(b.func, "rt_unimpl"),
            trap: helper(b.func, "rt_trap"),
            string: helper(b.func, "rt_string"),
            cpuid: helper(b.func, "rt_cpuid"),
            rdtsc: helper(b.func, "rt_rdtsc"),
            x87: helper(b.func, "rt_x87"),
            fpu_round: helper(b.func, "rt_fpu_round"),
            yield_: helper(b.func, "rt_yield"),
            poll: word(b.func, DATA_POLL),
            countdown: Some(word(b.func, DATA_COUNTDOWN)),
            measure: None,
            guest_sig: b.import_signature(guest_signature()),
        };
        let mut get_fn = |func: &mut ir::Function, a: u32| import(func, NS_GUEST, slot_of[&a], guest_signature());
        for m in Lifter::new(b, f, prog, smc, &refs, &mut get_fn, cfg, GuestMemory::Linear { base: opts.guest_base }).lift(code) {
            *missing.entry(m).or_default() += 1;
        }
        funcs[at as usize] = func;
    }
    for (h, &(addr, _)) in hooked.iter().enumerate() {
        let at = slot_of[&addr];
        funcs[at as usize] = stub(at, "rt_hook", Some(h as u32), &mut fctx, cfg);
    }
    funcs[foreign as usize] = stub(foreign, "rt_foreign", None, &mut fctx, cfg);
    Lifted { funcs, slot_of, hooked, foreign, missing }
}

/// The written module and what the runtime needs to use it.
pub struct Translated {
    pub wasm: Vec<u8>,
    /// guest address -> table slot (`table_base` + position)
    pub slots: BTreeMap<u32, u32>,
    pub foreign_slot: u32,
    /// the hooked functions in address order: (address, slot of the original)
    pub hooked: Vec<(u32, u32)>,
    /// where guest address 0 sits in linear memory (`Options::guest_base`)
    pub guest_base: u32,
    pub report: Report,
}

/// Numbers about a translation.
pub struct Report {
    pub functions: usize,
    pub instructions: usize,
    /// jump tables, and those proven complete
    pub tables: usize,
    pub proven: usize,
    /// functions whose blocks could not be nested
    pub tangled: Vec<u32>,
    /// and where they need switches: each switch's number of ways, by function
    pub switches: BTreeMap<u32, Vec<usize>>,
    pub max_locals: usize,
    /// each guest function's locals: what a frame costs in the engine's first compiler, about
    /// 4 bytes each (a hooked function's is its original's)
    pub locals: BTreeMap<u32, usize>,
    pub missing: BTreeMap<String, usize>,
}

/// Why the module was not written; `addr` is the guest function's (0: a stub).
#[derive(Debug)]
pub enum Error {
    TooManyLocals { addr: u32, locals: usize },
    Unhandled { addr: u32, what: String },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::TooManyLocals { addr, locals } => write!(f, "function {addr:#x} needs {locals} locals, more than the browser's engine takes"),
            Error::Unhandled { addr, what } => write!(f, "function {addr:#x}: the writer does not handle {what}"),
        }
    }
}

/// What the browser's runtime needs of a translation to fill its dispatch table: little-endian
/// `u32`s: the slot of the stub for calls that leave the recompiled code; the number of
/// functions and (guest address, slot) for each; the number of hooked ones and (address, slot of
/// the original) for each, in address order (the order the hooks' stubs count in).
pub fn slot_table(t: &Translated) -> Vec<u8> {
    let mut words = vec![t.foreign_slot, t.slots.len() as u32];
    words.extend(t.slots.iter().flat_map(|(&address, &slot)| [address, slot]));
    words.push(t.hooked.len() as u32);
    words.extend(t.hooked.iter().flat_map(|&(address, slot)| [address, slot]));
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The whole program as a WebAssembly module; `hooks` are the functions the host replaces.
pub fn translate(prog: &Program, smc: &Smc, code: &mut Code, hooks: &[u32], opts: &Options) -> Result<Translated, Error> {
    // writing recurses once per block of a function, thousands deep in the long ones
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(scope, || translate_here(prog, smc, code, hooks, opts));
        thread.expect("a thread for the translation").join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn translate_here(prog: &Program, smc: &Smc, code: &mut Code, hooks: &[u32], opts: &Options) -> Result<Translated, Error> {
    let mut lifted = lift_program(prog, smc, code, hooks, opts);
    // the guest address each position belongs to, for messages and the report
    let mut address = vec![0; lifted.funcs.len()];
    for (&a, &position) in &lifted.slot_of {
        address[position as usize] = a;
    }
    for &(a, position) in &lifted.hooked {
        address[position as usize] = a;
    }
    if opts.optimize {
        let isa = target();
        for (f, &addr) in lifted.funcs.iter_mut().zip(&address) {
            let mut context = cranelift_codegen::Context::for_function(std::mem::replace(f, ir::Function::new()));
            context.optimize(&*isa, &mut ControlPlane::default()).map_err(|e| Error::Unhandled { addr, what: format!("{e:?}") })?;
            *f = context.func;
        }
    }
    let written = module::write(&lifted, opts).map_err(|failure| match failure {
        module::Failure::TooManyLocals(p, locals) => Error::TooManyLocals { addr: address[p as usize], locals },
        module::Failure::Unhandled(p, what) => Error::Unhandled { addr: address[p as usize], what },
    })?;
    let report = Report {
        functions: prog.fns.len(),
        instructions: prog.fns.values().map(|f| f.ins.len()).sum(),
        tables: prog.fns.values().map(|f| f.tables.len()).sum(),
        proven: prog.fns.values().map(|f| f.proven.len()).sum(),
        tangled: written.switches.iter().map(|s| address[s.0 as usize]).collect(),
        switches: written.switches.iter().map(|s| (address[s.0 as usize], s.1.clone())).collect(),
        max_locals: written.max_locals,
        locals: lifted.slot_of.iter().map(|(&a, &p)| {
            let p = lifted.hooked.iter().find(|h| h.0 == a).map_or(p, |h| h.1);
            (a, written.locals[p as usize])
        }).collect(),
        missing: lifted.missing,
    };
    let slot = |position: u32| opts.table_base + position;
    Ok(Translated {
        wasm: written.wasm,
        slots: lifted.slot_of.iter().map(|(&a, &p)| (a, slot(p))).collect(),
        foreign_slot: slot(lifted.foreign),
        hooked: lifted.hooked.iter().map(|&(a, p)| (a, slot(p))).collect(),
        guest_base: opts.guest_base,
        report,
    })
}
