//! The module around the function bodies. It imports the runtime's memory, table, helpers and
//! the addresses of its two words (all from `env`), puts its functions into the table from
//! `table_base`, and exports `enter(cpu, slot)`.

use super::emit::{self, Indices, vt};
use super::{HELPERS, HELPER_TYPES, Lifted, Options, guest_signature};
use std::borrow::Cow;
use wasm_encoder::{CodeSection, ConstExpr, ElementSection, Elements, EntityType, ExportKind, ExportSection, FunctionSection, GlobalType, ImportSection, Instruction as W, MemoryType, Module, RefType, TableType, TypeSection, ValType};

pub(super) struct Written {
    pub wasm: Vec<u8>,
    pub max_locals: usize,
    /// each function's locals, by position
    pub locals: Vec<usize>,
    /// the functions whose blocks could not be nested, by position: the ways of each switch
    pub switches: Vec<(u32, Vec<usize>)>,
}

/// Why a function (by position) could not be written.
pub(super) enum Failure {
    TooManyLocals(u32, usize),
    Unhandled(u32, String),
}

type FunctionType = (Vec<ValType>, Vec<ValType>);

struct Types(Vec<FunctionType>);

impl Types {
    fn index(&mut self, t: FunctionType) -> u32 {
        match self.0.iter().position(|x| *x == t) {
            Some(i) => i as u32,
            None => {
                self.0.push(t);
                (self.0.len() - 1) as u32
            }
        }
    }
}

pub(super) fn write(lifted: &Lifted, opts: &Options) -> Result<Written, Failure> {
    let mut types = Types(Vec::new());
    let guest = guest_signature();
    let guest_type = types.index((guest.params.iter().map(|p| vt(p.value_type)).collect(), Vec::new()));
    let count = lifted.funcs.len() as u32;

    let mut imports = ImportSection::new();
    imports.import("env", "memory", EntityType::Memory(MemoryType { minimum: 0, maximum: None, memory64: false, shared: false, page_size_log2: None }));
    let slots = u64::from(opts.table_base + count);
    imports.import("env", "__indirect_function_table", EntityType::Table(TableType { element_type: RefType::FUNCREF, minimum: slots, maximum: None, table64: false, shared: false }));
    for (name, (params, result)) in HELPERS.iter().zip(HELPER_TYPES) {
        let t = types.index((params.iter().map(|&t| vt(t)).collect(), result.iter().map(|&t| vt(t)).collect()));
        imports.import("env", name, EntityType::Function(t));
    }
    // in the order of their external names (`DATA_POLL`, `DATA_COUNTDOWN`)
    for name in ["rt_poll", "rt_countdown"] {
        imports.import("env", name, EntityType::Global(GlobalType { val_type: ValType::I32, mutable: false, shared: false }));
    }

    let ix = Indices { guest_type, guest_base: opts.guest_base };
    let mut functions = FunctionSection::new();
    let mut codes = CodeSection::new();
    let (mut max_locals, mut switches, mut locals) = (0, Vec::new(), Vec::new());
    for (position, f) in lifted.funcs.iter().enumerate() {
        let position = position as u32;
        let body = emit::body(f, &ix).map_err(|what| Failure::Unhandled(position, what))?;
        if body.locals > opts.max_locals {
            return Err(Failure::TooManyLocals(position, body.locals));
        }
        max_locals = max_locals.max(body.locals);
        locals.push(body.locals);
        if !body.switches.is_empty() {
            switches.push((position, body.switches));
        }
        functions.function(guest_type);
        codes.function(&body.function);
    }
    let enter_type = types.index((vec![ValType::I32, ValType::I32], Vec::new()));
    functions.function(enter_type);
    let mut enter = wasm_encoder::Function::new_with_locals_types([]);
    for i in [W::LocalGet(0), W::LocalGet(1), W::CallIndirect { type_index: guest_type, table_index: 0 }, W::End] {
        enter.instruction(&i);
    }
    codes.function(&enter);

    let mut type_section = TypeSection::new();
    for (params, results) in &types.0 {
        type_section.ty().function(params.iter().copied(), results.iter().copied());
    }
    let first = HELPERS.len() as u32;
    let mut exports = ExportSection::new();
    exports.export("enter", ExportKind::Func, first + count);
    let list: Vec<u32> = (0..count).map(|k| first + k).collect();
    let mut elements = ElementSection::new();
    elements.active(None, &ConstExpr::i32_const(opts.table_base as i32), Elements::Functions(Cow::Borrowed(&list)));
    let mut module = Module::new();
    module.section(&type_section).section(&imports).section(&functions).section(&exports).section(&elements).section(&codes);
    Ok(Written { wasm: module.finish(), max_locals, locals, switches })
}
