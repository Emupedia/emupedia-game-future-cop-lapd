//! The lifter's second target: 32-bit pointers, the guest in linear memory.
#![cfg(feature = "translate")]

mod common;

use common::*;
use cranelift_codegen::ir::{InstructionData, types};
use cranelift_codegen::{isa, settings};
use iced_x86::IcedError;
use iced_x86::code_asm::*;

fn load_store_fild_fstp(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.push(esi)?;
    a.mov(esi, SCRATCH as i32)?;
    a.mov(eax, dword_ptr(esi))?;
    a.mov(dword_ptr(esi + 4), eax)?;
    a.fild(dword_ptr(esi))?;
    a.fstp(qword_ptr(esi + 8))?;
    a.pop(esi)?;
    a.ret()?;
    Ok(())
}

#[test]
fn linear_code_uses_32_bit_addresses() {
    let t = lifted(&[("m", load_store_fild_fstp as Snippet)]);
    let isa = isa::lookup_by_name("pulley32").unwrap().finish(settings::Flags::new(settings::builder())).unwrap();
    for f in &t.funcs {
        cranelift_codegen::verify_function(f, &*isa).unwrap();
        assert_eq!(f.signature.params[0].value_type, types::I32);
        for i in f.layout.blocks().flat_map(|b| f.layout.block_insts(b)) {
            match f.dfg.insts[i] {
                InstructionData::Load { arg, .. } => assert_eq!(f.dfg.value_type(arg), types::I32),
                InstructionData::Store { args, .. } => assert_eq!(f.dfg.value_type(args[1]), types::I32),
                _ => {}
            }
        }
    }
    assert!(t.missing.is_empty());
}
