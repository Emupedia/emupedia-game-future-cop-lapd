//! One function's WebAssembly body from its cleaned-up Cranelift IR: one local per value,
//! control flow nested as `shape` says (where a loop has several ways in, a `br_table` switch
//! before them).

use super::shape::{Node, Shape, shape};
use super::{HELPERS, NS_HELPER};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{Block, BlockArg, BlockCall, ExternalName, Function, GlobalValueData, Inst, InstructionData, Opcode, Type, Value, ValueDef, types};
use std::borrow::Cow;
use std::collections::HashMap;
use wasm_encoder::{BlockType, Instruction as W, MemArg, ValType};

/// What the writer needs to know about the module around a function.
pub struct Indices {
    /// the type of guest functions
    pub guest_type: u32,
    /// where guest address 0 sits in linear memory
    pub guest_base: u32,
}

pub struct Body {
    pub function: wasm_encoder::Function,
    pub locals: usize,
    /// the switches needed where its blocks could not be nested: each one's number of ways
    pub switches: Vec<usize>,
}

pub fn vt(t: Type) -> ValType {
    match t {
        types::I8 | types::I16 | types::I32 => ValType::I32,
        types::I64 => ValType::I64,
        types::F32 => ValType::F32,
        types::F64 => ValType::F64,
        t => panic!("type {t}"),
    }
}

/// The body of `f`; Err names an operation the writer does not know.
pub fn body(f: &Function, ix: &Indices) -> Result<Body, String> {
    let mut tr = Tr::new(f, ix);
    tr.do_tree(0);
    if let Some(what) = tr.unhandled {
        return Err(what);
    }
    let mut function = wasm_encoder::Function::new_with_locals_types(tr.locals.iter().copied());
    for i in &tr.code {
        function.instruction(i);
    }
    // the validator sees a way past the last block
    function.instruction(&W::Unreachable);
    function.instruction(&W::End);
    let switches = (0..tr.shape.nodes.len()).filter(|&v| tr.shape.nodes[v] == Node::Switch).map(|v| tr.shape.edges[v].len()).collect();
    Ok(Body { function, locals: tr.locals.len(), switches })
}

#[derive(Clone, Copy, PartialEq)]
enum Label {
    Block(usize),
    Loop(usize),
    If,
}

struct Tr<'a> {
    f: &'a Function,
    ix: &'a Indices,
    local: HashMap<Value, u32>,
    locals: Vec<ValType>,
    code: Vec<W<'static>>,
    shape: Shape,
    /// each switch node's local: the number of the way to take there
    numbers: HashMap<usize, u32>,
    labels: Vec<Label>,
    /// an operation the writer does not know (the first one met)
    unhandled: Option<String>,
}

impl<'a> Tr<'a> {
    fn new(f: &'a Function, ix: &'a Indices) -> Self {
        let shape = shape(f);
        // one local per value; the CPU pointer is the parameter
        let entry = f.layout.entry_block().expect("a function without blocks");
        let mut local = HashMap::from([(f.dfg.block_params(entry)[0], 0)]);
        let mut locals = Vec::new();
        for &v in &shape.order {
            let Node::Block(b) = shape.nodes[v] else { continue };
            let params = if b == entry { &[] } else { f.dfg.block_params(b) };
            let results = f.layout.block_insts(b).flat_map(|i| f.dfg.inst_results(i));
            for &v in params.iter().chain(results) {
                local.entry(v).or_insert_with(|| {
                    locals.push(vt(f.dfg.value_type(v)));
                    locals.len() as u32
                });
            }
        }
        let mut numbers = HashMap::new();
        for (v, _) in shape.nodes.iter().enumerate().filter(|(_, n)| **n == Node::Switch) {
            locals.push(ValType::I32);
            numbers.insert(v, locals.len() as u32);
        }
        Tr { f, ix, local, locals, code: Vec::new(), shape, numbers, labels: Vec::new(), unhandled: None }
    }

    fn depth(&self, l: Label) -> u32 {
        let at = self.labels.iter().rposition(|&x| x == l).expect("label not in scope");
        (self.labels.len() - 1 - at) as u32
    }

    fn do_tree(&mut self, x: usize) {
        let mut ys: Vec<usize> = self.shape.children[x].iter().copied().filter(|&c| self.shape.merge[c]).collect();
        ys.sort_by_key(|&c| std::cmp::Reverse(self.shape.rpo[c]));
        if self.shape.header[x] {
            self.code.push(W::Loop(BlockType::Empty));
            self.labels.push(Label::Loop(x));
            self.node_within(x, &ys);
            self.labels.pop();
            self.code.push(W::End);
        } else {
            self.node_within(x, &ys);
        }
    }

    fn node_within(&mut self, x: usize, ys: &[usize]) {
        match ys.split_first() {
            Some((&y, rest)) => {
                self.code.push(W::Block(BlockType::Empty));
                self.labels.push(Label::Block(y));
                self.node_within(x, rest);
                self.labels.pop();
                self.code.push(W::End);
                self.do_tree(y);
            }
            None => match self.shape.nodes[x] {
                Node::Start => self.go(x, 0),
                Node::Block(b) => self.block_body(x, b),
                Node::Switch => self.switch(x),
            },
        }
    }

    /// A switch before a loop's ways in: the way its local numbers.
    fn switch(&mut self, x: usize) {
        let ways = self.shape.edges[x].len();
        for _ in 0..ways {
            self.code.push(W::Block(BlockType::Empty));
            self.labels.push(Label::If);
        }
        self.code.push(W::LocalGet(self.numbers[&x]));
        self.code.push(W::BrTable(Cow::Owned((0..ways as u32 - 1).collect()), ways as u32 - 1));
        for k in 0..ways {
            self.labels.pop();
            self.code.push(W::End);
            self.go(x, k);
        }
    }

    /// Goes along node `src`'s `k`th way out.
    fn go(&mut self, src: usize, k: usize) {
        let edge = self.shape.edges[src][k].clone();
        for &(switch, number) in &edge.sets {
            self.code.push(W::I32Const(number as i32));
            self.code.push(W::LocalSet(self.numbers[&switch]));
        }
        let to = edge.to;
        if self.shape.rpo[to] <= self.shape.rpo[src] {
            let d = self.depth(Label::Loop(to));
            self.code.push(W::Br(d));
        } else if self.shape.merge[to] {
            let d = self.depth(Label::Block(to));
            self.code.push(W::Br(d));
        } else {
            self.do_tree(to);
        }
    }

    /// `go`, passing the arguments of `call` to the block it is for.
    fn branch_to(&mut self, src: usize, k: usize, call: BlockCall) {
        let f = self.f;
        let target = call.block(&f.dfg.value_lists);
        let args: Vec<Value> = call.args(&f.dfg.value_lists).map(|a| match a {
            BlockArg::Value(v) => f.dfg.resolve_aliases(v),
            other => panic!("block argument {other:?}"),
        }).collect();
        for &a in &args {
            self.get(a);
        }
        for &p in f.dfg.block_params(target).iter().rev() {
            self.code.push(W::LocalSet(self.local[&p]));
        }
        self.go(src, k);
    }

    fn get(&mut self, v: Value) {
        let v = self.f.dfg.resolve_aliases(v);
        let l = *self.local.get(&v).unwrap_or_else(|| panic!("no local for {v}"));
        self.code.push(W::LocalGet(l));
    }

    fn def_of(&self, v: Value) -> Option<(Opcode, Vec<Value>)> {
        match self.f.dfg.value_def(self.f.dfg.resolve_aliases(v)) {
            ValueDef::Result(i, _) => Some((self.f.dfg.insts[i].opcode(), self.f.dfg.inst_args(i).iter().map(|&a| self.f.dfg.resolve_aliases(a)).collect())),
            _ => None,
        }
    }

    /// The value of `v` when it is a constant.
    fn constant(&self, v: Value) -> Option<i64> {
        let ValueDef::Result(i, _) = self.f.dfg.value_def(self.f.dfg.resolve_aliases(v)) else { return None };
        match self.f.dfg.insts[i] {
            InstructionData::UnaryImm { imm, .. } => Some(imm.into()),
            _ => None,
        }
    }

    /// Pushes a load's or store's address and returns its memory argument: the guest base
    /// added by the lifter becomes the access's own offset.
    fn address(&mut self, a: Value, offset: i32) -> MemArg {
        let mut a = self.f.dfg.resolve_aliases(a);
        let mut off = i64::from(offset);
        if let Some((Opcode::Iadd, args)) = self.def_of(a) {
            let base = i64::from(self.ix.guest_base);
            let is_base = |v| self.constant(v).is_some_and(|c| c as u32 as i64 == base);
            if let Some(other) = [(args[0], args[1]), (args[1], args[0])].into_iter().find_map(|(c, x)| is_base(c).then_some(x)) {
                a = other;
                off += base;
            }
        }
        self.get(a);
        if off < 0 {
            self.code.extend([W::I32Const(off as i32), W::I32Add]);
            off = 0;
        }
        MemArg { offset: off as u64, align: 0, target: wasm_encoder::MemArgTarget::Memory(0), ordering: None }
    }

    fn mask(&mut self, t: Type) {
        match t {
            types::I8 => self.code.extend([W::I32Const(0xff), W::I32And]),
            types::I16 => self.code.extend([W::I32Const(0xffff), W::I32And]),
            _ => {}
        }
    }

    /// Pushes `v`, sign-extended within its wasm type when it is a narrow one.
    fn get_signed(&mut self, v: Value) {
        self.get(v);
        match self.f.dfg.value_type(v) {
            types::I8 => self.code.push(W::I32Extend8S),
            types::I16 => self.code.push(W::I32Extend16S),
            _ => {}
        }
    }

    /// Pushes a shift amount in the wasm type of the shifted value, within its width.
    fn amount(&mut self, v: Value, t: Type) {
        self.get(v);
        let have = vt(self.f.dfg.value_type(v));
        match (have, vt(t)) {
            (ValType::I32, ValType::I64) => self.code.push(W::I64ExtendI32U),
            (ValType::I64, ValType::I32) => self.code.push(W::I32WrapI64),
            _ => {}
        }
        if t == types::I8 || t == types::I16 {
            self.code.extend([W::I32Const(t.bits() as i32 - 1), W::I32And]);
        }
    }

    fn block_body(&mut self, x: usize, b: Block) {
        let f = self.f;
        let insts: Vec<Inst> = f.layout.block_insts(b).collect();
        for i in insts {
            self.inst(x, i);
        }
    }

    fn set_result(&mut self, i: Inst) {
        let r = self.f.dfg.first_result(i);
        self.code.push(W::LocalSet(self.local[&r]));
    }

    fn inst(&mut self, x: usize, i: Inst) {
        use Opcode as O;
        let f = self.f;
        let data = f.dfg.insts[i];
        let op = data.opcode();
        let args: Vec<Value> = f.dfg.inst_args(i).iter().map(|&a| f.dfg.resolve_aliases(a)).collect();
        let result = f.dfg.inst_results(i).first().copied();
        let rt = result.map(|r| f.dfg.value_type(r));
        let at = args.first().map(|&a| f.dfg.value_type(a));
        let wide = |t: Option<Type>| t == Some(types::I64);

        match data {
            InstructionData::Jump { destination, .. } => {
                self.branch_to(x, 0, destination);
                return;
            }
            InstructionData::Brif { blocks, .. } => {
                self.get(args[0]);
                if wide(at) {
                    self.code.extend([W::I64Const(0), W::I64Ne]);
                }
                self.code.push(W::If(BlockType::Empty));
                self.labels.push(Label::If);
                self.branch_to(x, 0, blocks[0]);
                self.code.push(W::Else);
                self.branch_to(x, 1, blocks[1]);
                self.labels.pop();
                self.code.push(W::End);
                return;
            }
            InstructionData::BranchTable { table, .. } => {
                // one small block per entry: it passes that entry's arguments and branches on
                let all: Vec<BlockCall> = f.dfg.jump_tables[table].all_branches().to_vec();
                for _ in 0..all.len() {
                    self.code.push(W::Block(BlockType::Empty));
                    self.labels.push(Label::If);
                }
                self.get(args[0]);
                // entry 0 is the default, entry k is table entry k - 1
                let cases: Vec<u32> = (1..all.len() as u32).collect();
                self.code.push(W::BrTable(Cow::Owned(cases), 0));
                for (k, &call) in all.iter().enumerate() {
                    self.labels.pop();
                    self.code.push(W::End);
                    self.branch_to(x, k, call);
                }
                return;
            }
            InstructionData::Call { func_ref, .. } => {
                let ext = &f.dfg.ext_funcs[func_ref];
                let ExternalName::User(name) = ext.name else { panic!("call of {:?}", ext.name) };
                let name = &f.params.user_named_funcs()[name];
                let target = match name.namespace {
                    NS_HELPER => name.index,
                    _ => HELPERS.len() as u32 + name.index,
                };
                for &a in &args {
                    self.get(a);
                }
                if op == O::ReturnCall {
                    self.code.push(W::ReturnCall(target));
                } else {
                    self.code.push(W::Call(target));
                    for &r in f.dfg.inst_results(i).iter().rev() {
                        self.code.push(W::LocalSet(self.local[&r]));
                    }
                }
                return;
            }
            InstructionData::CallIndirect { .. } => {
                // the callee is the table slot `rt_lookup` answered
                for &a in &args[1..] {
                    self.get(a);
                }
                self.get(args[0]);
                if op == O::ReturnCallIndirect {
                    self.code.push(W::ReturnCallIndirect { type_index: self.ix.guest_type, table_index: 0 });
                } else {
                    self.code.push(W::CallIndirect { type_index: self.ix.guest_type, table_index: 0 });
                }
                return;
            }
            InstructionData::Load { offset, .. } => {
                {
                    let m = self.address(args[0], offset.into());
                    let t = rt.unwrap();
                    self.code.push(match (op, t) {
                        (O::Load, types::I8) | (O::Uload8, types::I32) => W::I32Load8U(m),
                        (O::Load, types::I16) | (O::Uload16, types::I32) => W::I32Load16U(m),
                        (O::Sload8, types::I32) => W::I32Load8S(m),
                        (O::Sload16, types::I32) => W::I32Load16S(m),
                        (O::Load, types::I32) => W::I32Load(m),
                        (O::Load, types::I64) => W::I64Load(m),
                        (O::Uload8, types::I64) => W::I64Load8U(m),
                        (O::Uload16, types::I64) => W::I64Load16U(m),
                        (O::Uload32, types::I64) => W::I64Load32U(m),
                        (O::Sload8, types::I64) => W::I64Load8S(m),
                        (O::Sload16, types::I64) => W::I64Load16S(m),
                        (O::Sload32, types::I64) => W::I64Load32S(m),
                        (O::Load, types::F32) => W::F32Load(m),
                        (O::Load, types::F64) => W::F64Load(m),
                        x => panic!("load {x:?}"),
                    });
                }
                self.set_result(i);
                return;
            }
            InstructionData::Store { offset, .. } => {
                let m = self.address(args[1], offset.into());
                self.get(args[0]);
                let t = at.unwrap();
                self.code.push(match (op, t) {
                    (O::Store, types::I8) | (O::Istore8, types::I32) => W::I32Store8(m),
                    (O::Store, types::I16) | (O::Istore16, types::I32) => W::I32Store16(m),
                    (O::Store, types::I32) => W::I32Store(m),
                    (O::Store, types::I64) => W::I64Store(m),
                    (O::Istore8, types::I64) => W::I64Store8(m),
                    (O::Istore16, types::I64) => W::I64Store16(m),
                    (O::Istore32, types::I64) => W::I64Store32(m),
                    (O::Store, types::F32) => W::F32Store(m),
                    (O::Store, types::F64) => W::F64Store(m),
                    x => panic!("store {x:?}"),
                });
                return;
            }
            _ => {}
        }

        if op == O::Return {
            for &a in &args {
                self.get(a);
            }
            self.code.push(W::Return);
            return;
        }

        let t = rt.expect("an instruction without a result");
        let w = wide(rt);
        match op {
            O::Iconst => {
                let InstructionData::UnaryImm { imm, .. } = data else { panic!("iconst") };
                let v: i64 = imm.into();
                self.code.push(match t {
                    types::I64 => W::I64Const(v),
                    types::I8 => W::I32Const(v as i32 & 0xff),
                    types::I16 => W::I32Const(v as i32 & 0xffff),
                    _ => W::I32Const(v as i32),
                });
            }
            O::F64const => {
                let InstructionData::UnaryIeee64 { imm, .. } = data else { panic!("f64const") };
                self.code.push(W::F64Const(f64::from_bits(imm.bits()).into()));
            }
            O::F32const => {
                let InstructionData::UnaryIeee32 { imm, .. } = data else { panic!("f32const") };
                self.code.push(W::F32Const(f32::from_bits(imm.bits()).into()));
            }
            O::SymbolValue => {
                // the runtime's words: imported globals holding their addresses
                let InstructionData::UnaryGlobalValue { global_value, .. } = data else { panic!("symbol") };
                let GlobalValueData::Symbol { name: ExternalName::User(name), .. } = f.global_values[global_value] else { panic!("global value") };
                self.code.push(W::GlobalGet(f.params.user_named_funcs()[name].index));
            }
            O::Iadd | O::Isub | O::Imul | O::Band | O::Bor | O::Bxor | O::Udiv | O::Urem => {
                self.get(args[0]);
                self.get(args[1]);
                self.code.push(match (op, w) {
                    (O::Iadd, false) => W::I32Add,
                    (O::Iadd, true) => W::I64Add,
                    (O::Isub, false) => W::I32Sub,
                    (O::Isub, true) => W::I64Sub,
                    (O::Imul, false) => W::I32Mul,
                    (O::Imul, true) => W::I64Mul,
                    (O::Band, false) => W::I32And,
                    (O::Band, true) => W::I64And,
                    (O::Bor, false) => W::I32Or,
                    (O::Bor, true) => W::I64Or,
                    (O::Bxor, false) => W::I32Xor,
                    (O::Bxor, true) => W::I64Xor,
                    (O::Udiv, false) => W::I32DivU,
                    (O::Udiv, true) => W::I64DivU,
                    (O::Urem, false) => W::I32RemU,
                    (O::Urem, true) => W::I64RemU,
                    _ => unreachable!(),
                });
                self.mask(t);
            }
            O::Sdiv | O::Srem => {
                self.get_signed(args[0]);
                self.get_signed(args[1]);
                self.code.push(match (op, w) {
                    (O::Sdiv, false) => W::I32DivS,
                    (O::Sdiv, true) => W::I64DivS,
                    (O::Srem, false) => W::I32RemS,
                    _ => W::I64RemS,
                });
                self.mask(t);
            }
            O::Bnot => {
                self.get(args[0]);
                if w {
                    self.code.extend([W::I64Const(-1), W::I64Xor]);
                } else {
                    self.code.extend([W::I32Const(-1), W::I32Xor]);
                }
                self.mask(t);
            }
            O::Ineg => {
                self.code.push(if w { W::I64Const(0) } else { W::I32Const(0) });
                self.get(args[0]);
                self.code.push(if w { W::I64Sub } else { W::I32Sub });
                self.mask(t);
            }
            O::Ishl | O::Ushr | O::Sshr => {
                if op == O::Sshr {
                    self.get_signed(args[0]);
                } else {
                    self.get(args[0]);
                }
                self.amount(args[1], t);
                self.code.push(match (op, w) {
                    (O::Ishl, false) => W::I32Shl,
                    (O::Ishl, true) => W::I64Shl,
                    (O::Ushr, false) => W::I32ShrU,
                    (O::Ushr, true) => W::I64ShrU,
                    (O::Sshr, false) => W::I32ShrS,
                    _ => W::I64ShrS,
                });
                self.mask(t);
            }
            O::Rotl | O::Rotr => {
                if t == types::I8 || t == types::I16 {
                    let width = t.bits() as i32;
                    let (first, second) = if op == O::Rotl { (W::I32Shl, W::I32ShrU) } else { (W::I32ShrU, W::I32Shl) };
                    self.get(args[0]);
                    self.amount(args[1], t);
                    self.code.push(first);
                    self.get(args[0]);
                    self.code.push(W::I32Const(width));
                    self.amount(args[1], t);
                    self.code.extend([W::I32Sub, W::I32Const(width - 1), W::I32And]);
                    self.code.push(second);
                    self.code.push(W::I32Or);
                    self.mask(t);
                } else {
                    self.get(args[0]);
                    self.amount(args[1], t);
                    self.code.push(match (op, w) {
                        (O::Rotl, false) => W::I32Rotl,
                        (O::Rotl, true) => W::I64Rotl,
                        (O::Rotr, false) => W::I32Rotr,
                        _ => W::I64Rotr,
                    });
                }
            }
            O::Umulhi | O::Smulhi => {
                let signed = op == O::Smulhi;
                match t {
                    types::I32 => {
                        for &a in &args[..2] {
                            self.get(a);
                            self.code.push(if signed { W::I64ExtendI32S } else { W::I64ExtendI32U });
                        }
                        self.code.extend([W::I64Mul, W::I64Const(32), W::I64ShrU, W::I32WrapI64]);
                    }
                    types::I8 | types::I16 => {
                        for &a in &args[..2] {
                            if signed {
                                self.get_signed(a);
                            } else {
                                self.get(a);
                            }
                        }
                        self.code.extend([W::I32Mul, W::I32Const(t.bits() as i32), W::I32ShrU]);
                        self.mask(t);
                    }
                    types::I64 => {
                        // the upper half of the 128 bit product, from 32 bit halves
                        let (a, c) = (args[0], args[1]);
                        let half = |s: &mut Self, v: Value, high: bool| {
                            s.get(v);
                            if high {
                                s.code.extend([W::I64Const(32), W::I64ShrU]);
                            } else {
                                s.code.extend([W::I64Const(0xffff_ffff), W::I64And]);
                            }
                        };
                        let product = |s: &mut Self, ah: bool, ch: bool| {
                            half(s, a, ah);
                            half(s, c, ch);
                            s.code.push(W::I64Mul);
                        };
                        // carry out of the middle column
                        product(self, false, false);
                        self.code.extend([W::I64Const(32), W::I64ShrU]);
                        product(self, false, true);
                        self.code.extend([W::I64Const(0xffff_ffff), W::I64And, W::I64Add]);
                        product(self, true, false);
                        self.code.extend([W::I64Const(0xffff_ffff), W::I64And, W::I64Add, W::I64Const(32), W::I64ShrU]);
                        product(self, false, true);
                        self.code.extend([W::I64Const(32), W::I64ShrU, W::I64Add]);
                        product(self, true, false);
                        self.code.extend([W::I64Const(32), W::I64ShrU, W::I64Add]);
                        product(self, true, true);
                        self.code.push(W::I64Add);
                        if signed {
                            for (x, y) in [(a, c), (c, a)] {
                                self.get(x);
                                self.code.extend([W::I64Const(63), W::I64ShrS]);
                                self.get(y);
                                self.code.extend([W::I64And, W::I64Sub]);
                            }
                        }
                    }
                    _ => panic!("mulhi of {t}"),
                }
            }
            O::Popcnt => {
                self.get(args[0]);
                self.code.push(if w { W::I64Popcnt } else { W::I32Popcnt });
            }
            O::Bswap => match t {
                types::I32 => {
                    self.get(args[0]);
                    self.code.extend([W::I32Const(8), W::I32Rotr, W::I32Const(0xff00ff00u32 as i32), W::I32And]);
                    self.get(args[0]);
                    self.code.extend([W::I32Const(8), W::I32Rotl, W::I32Const(0x00ff00ff), W::I32And, W::I32Or]);
                }
                types::I16 => {
                    self.get(args[0]);
                    self.code.extend([W::I32Const(8), W::I32Shl]);
                    self.get(args[0]);
                    self.code.extend([W::I32Const(8), W::I32ShrU, W::I32Or]);
                    self.mask(t);
                }
                _ => panic!("bswap of {t}"),
            },
            O::Icmp => {
                let InstructionData::IntCompare { cond, .. } = data else { panic!("icmp") };
                use IntCC as C;
                let signed = matches!(cond, C::SignedLessThan | C::SignedLessThanOrEqual | C::SignedGreaterThan | C::SignedGreaterThanOrEqual);
                for &a in &args[..2] {
                    if signed {
                        self.get_signed(a);
                    } else {
                        self.get(a);
                    }
                }
                self.code.push(match (cond, wide(at)) {
                    (C::Equal, false) => W::I32Eq,
                    (C::Equal, true) => W::I64Eq,
                    (C::NotEqual, false) => W::I32Ne,
                    (C::NotEqual, true) => W::I64Ne,
                    (C::SignedLessThan, false) => W::I32LtS,
                    (C::SignedLessThan, true) => W::I64LtS,
                    (C::SignedLessThanOrEqual, false) => W::I32LeS,
                    (C::SignedLessThanOrEqual, true) => W::I64LeS,
                    (C::SignedGreaterThan, false) => W::I32GtS,
                    (C::SignedGreaterThan, true) => W::I64GtS,
                    (C::SignedGreaterThanOrEqual, false) => W::I32GeS,
                    (C::SignedGreaterThanOrEqual, true) => W::I64GeS,
                    (C::UnsignedLessThan, false) => W::I32LtU,
                    (C::UnsignedLessThan, true) => W::I64LtU,
                    (C::UnsignedLessThanOrEqual, false) => W::I32LeU,
                    (C::UnsignedLessThanOrEqual, true) => W::I64LeU,
                    (C::UnsignedGreaterThan, false) => W::I32GtU,
                    (C::UnsignedGreaterThan, true) => W::I64GtU,
                    (C::UnsignedGreaterThanOrEqual, false) => W::I32GeU,
                    (C::UnsignedGreaterThanOrEqual, true) => W::I64GeU,
                });
            }
            O::Fcmp => {
                let InstructionData::FloatCompare { cond, .. } = data else { panic!("fcmp") };
                use FloatCC as C;
                let single = at == Some(types::F32);
                let (eq, ne, lt, le, gt, ge) = if single { (W::F32Eq, W::F32Ne, W::F32Lt, W::F32Le, W::F32Gt, W::F32Ge) } else { (W::F64Eq, W::F64Ne, W::F64Lt, W::F64Le, W::F64Gt, W::F64Ge) };
                let (a, c) = (args[0], args[1]);
                let one = |s: &mut Self, x: Value, y: Value, o: &W<'static>| {
                    s.get(x);
                    s.get(y);
                    s.code.push(o.clone());
                };
                match cond {
                    C::Equal => one(self, a, c, &eq),
                    C::NotEqual => one(self, a, c, &ne),
                    C::LessThan => one(self, a, c, &lt),
                    C::LessThanOrEqual => one(self, a, c, &le),
                    C::GreaterThan => one(self, a, c, &gt),
                    C::GreaterThanOrEqual => one(self, a, c, &ge),
                    C::Ordered => {
                        one(self, a, a, &eq);
                        one(self, c, c, &eq);
                        self.code.push(W::I32And);
                    }
                    C::Unordered => {
                        one(self, a, a, &ne);
                        one(self, c, c, &ne);
                        self.code.push(W::I32Or);
                    }
                    C::OrderedNotEqual | C::UnorderedOrEqual => {
                        one(self, a, c, &lt);
                        one(self, a, c, &gt);
                        self.code.push(W::I32Or);
                        if cond == C::UnorderedOrEqual {
                            self.code.push(W::I32Eqz);
                        }
                    }
                    C::UnorderedOrLessThan => {
                        one(self, a, c, &ge);
                        self.code.push(W::I32Eqz);
                    }
                    C::UnorderedOrLessThanOrEqual => {
                        one(self, a, c, &gt);
                        self.code.push(W::I32Eqz);
                    }
                    C::UnorderedOrGreaterThan => {
                        one(self, a, c, &le);
                        self.code.push(W::I32Eqz);
                    }
                    C::UnorderedOrGreaterThanOrEqual => {
                        one(self, a, c, &lt);
                        self.code.push(W::I32Eqz);
                    }
                }
            }
            O::Select => {
                self.get(args[1]);
                self.get(args[2]);
                self.get(args[0]);
                if wide(at) {
                    self.code.extend([W::I64Const(0), W::I64Ne]);
                }
                self.code.push(W::Select);
            }
            O::Uextend => {
                self.get(args[0]);
                if w {
                    self.code.push(W::I64ExtendI32U);
                }
            }
            O::Sextend => {
                self.get_signed(args[0]);
                if w {
                    self.code.push(W::I64ExtendI32S);
                } else {
                    self.mask(t);
                }
            }
            O::Ireduce => {
                self.get(args[0]);
                if wide(at) {
                    self.code.push(W::I32WrapI64);
                }
                self.mask(t);
            }
            O::Fadd | O::Fsub | O::Fmul | O::Fdiv => {
                self.get(args[0]);
                self.get(args[1]);
                let single = t == types::F32;
                self.code.push(match (op, single) {
                    (O::Fadd, false) => W::F64Add,
                    (O::Fadd, true) => W::F32Add,
                    (O::Fsub, false) => W::F64Sub,
                    (O::Fsub, true) => W::F32Sub,
                    (O::Fmul, false) => W::F64Mul,
                    (O::Fmul, true) => W::F32Mul,
                    (O::Fdiv, false) => W::F64Div,
                    _ => W::F32Div,
                });
            }
            O::Sqrt | O::Floor | O::Ceil | O::Trunc | O::Nearest | O::Fabs | O::Fneg => {
                self.get(args[0]);
                let single = t == types::F32;
                self.code.push(match (op, single) {
                    (O::Sqrt, false) => W::F64Sqrt,
                    (O::Sqrt, true) => W::F32Sqrt,
                    (O::Floor, false) => W::F64Floor,
                    (O::Floor, true) => W::F32Floor,
                    (O::Ceil, false) => W::F64Ceil,
                    (O::Ceil, true) => W::F32Ceil,
                    (O::Trunc, false) => W::F64Trunc,
                    (O::Trunc, true) => W::F32Trunc,
                    (O::Nearest, false) => W::F64Nearest,
                    (O::Nearest, true) => W::F32Nearest,
                    (O::Fabs, false) => W::F64Abs,
                    (O::Fabs, true) => W::F32Abs,
                    (O::Fneg, false) => W::F64Neg,
                    _ => W::F32Neg,
                });
            }
            O::Fpromote => {
                self.get(args[0]);
                self.code.push(W::F64PromoteF32);
            }
            O::Fdemote => {
                self.get(args[0]);
                self.code.push(W::F32DemoteF64);
            }
            O::FcvtFromSint | O::FcvtFromUint => {
                let signed = op == O::FcvtFromSint;
                if signed {
                    self.get_signed(args[0]);
                } else {
                    self.get(args[0]);
                }
                self.code.push(match (t, wide(at), signed) {
                    (types::F64, false, true) => W::F64ConvertI32S,
                    (types::F64, true, true) => W::F64ConvertI64S,
                    (types::F32, false, true) => W::F32ConvertI32S,
                    (types::F32, true, true) => W::F32ConvertI64S,
                    (types::F64, false, false) => W::F64ConvertI32U,
                    (types::F64, true, false) => W::F64ConvertI64U,
                    (types::F32, false, false) => W::F32ConvertI32U,
                    _ => W::F32ConvertI64U,
                });
            }
            O::FcvtToSintSat => {
                self.get(args[0]);
                self.code.push(match (t, at.unwrap()) {
                    (types::I32, types::F64) => W::I32TruncSatF64S,
                    (types::I64, types::F64) => W::I64TruncSatF64S,
                    (types::I32, types::F32) => W::I32TruncSatF32S,
                    (types::I64, types::F32) => W::I64TruncSatF32S,
                    x => panic!("fcvt_to_sint_sat {x:?}"),
                });
            }
            O::Bitcast => {
                self.get(args[0]);
                self.code.push(match (at.unwrap(), t) {
                    (types::F64, types::I64) => W::I64ReinterpretF64,
                    (types::I64, types::F64) => W::F64ReinterpretI64,
                    (types::F32, types::I32) => W::I32ReinterpretF32,
                    (types::I32, types::F32) => W::F32ReinterpretI32,
                    x => panic!("bitcast {x:?}"),
                });
            }
            O::Smin | O::Smax | O::Umin | O::Umax => {
                self.get(args[0]);
                self.get(args[1]);
                let signed = op == O::Smin || op == O::Smax;
                for &a in &args[..2] {
                    if signed {
                        self.get_signed(a);
                    } else {
                        self.get(a);
                    }
                }
                self.code.push(match (op, w) {
                    (O::Smin, false) => W::I32LtS,
                    (O::Smin, true) => W::I64LtS,
                    (O::Smax, false) => W::I32GtS,
                    (O::Smax, true) => W::I64GtS,
                    (O::Umin, false) => W::I32LtU,
                    (O::Umin, true) => W::I64LtU,
                    (O::Umax, false) => W::I32GtU,
                    _ => W::I64GtU,
                });
                self.code.push(W::Select);
            }
            O::Iabs => {
                self.code.push(if w { W::I64Const(0) } else { W::I32Const(0) });
                self.get_signed(args[0]);
                self.code.push(if w { W::I64Sub } else { W::I32Sub });
                self.get_signed(args[0]);
                self.get_signed(args[0]);
                self.code.push(if w { W::I64Const(0) } else { W::I32Const(0) });
                self.code.push(if w { W::I64LtS } else { W::I32LtS });
                self.code.push(W::Select);
                self.mask(t);
            }
            O::Bitselect => {
                self.get(args[1]);
                self.get(args[0]);
                self.code.push(if w { W::I64And } else { W::I32And });
                self.get(args[2]);
                self.get(args[0]);
                self.code.push(if w { W::I64Const(-1) } else { W::I32Const(-1) });
                self.code.push(if w { W::I64Xor } else { W::I32Xor });
                self.code.push(if w { W::I64And } else { W::I32And });
                self.code.push(if w { W::I64Or } else { W::I32Or });
                self.mask(t);
            }
            O::Clz => {
                self.get(args[0]);
                match t {
                    types::I64 => self.code.push(W::I64Clz),
                    types::I32 => self.code.push(W::I32Clz),
                    _ => self.code.extend([W::I32Clz, W::I32Const(32 - t.bits() as i32), W::I32Sub]),
                }
            }
            O::Ctz => {
                self.get(args[0]);
                match t {
                    types::I64 => self.code.push(W::I64Ctz),
                    types::I32 => self.code.push(W::I32Ctz),
                    _ => self.code.extend([W::I32Const(1 << t.bits()), W::I32Or, W::I32Ctz]),
                }
            }
            other => {
                self.unhandled.get_or_insert_with(|| other.to_string());
                return;
            }
        }
        self.set_result(i);
    }
}
