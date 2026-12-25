//! `FCOP_MEASURE`: how deep the game's calls nest, which decides how deep the browser's engine
//! must be able to go, and the heap's top, which sizes the guest's memory there.

mod common;

use common::*;
use fcop::rt;
use iced_x86::IcedError;
use iced_x86::code_asm::*;

/// `recurse(n)`: pushes n-1 and calls itself until 0.
fn recurse(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut top = a.create_label();
    let mut out = a.create_label();
    a.set_label(&mut top)?;
    a.mov(ecx, dword_ptr(esp + 4))?;
    a.test(ecx, ecx)?;
    a.jz(out)?;
    a.dec(ecx)?;
    a.push(ecx)?;
    a.call(top)?;
    a.add(esp, 4)?;
    a.set_label(&mut out)?;
    a.ret()?;
    Ok(())
}

#[test]
fn nesting_of_guest_calls_is_counted() {
    rt::set_measuring(true);
    let g = Guest::new(&[("recurse", recurse as Snippet)]);
    g.call(0, &[5]);
    let (depth, chain) = rt::deepest();
    assert_eq!(depth, 5);
    assert_eq!(chain.len(), 5);
    assert!(rt::report(0x234_0000).starts_with("measure: depth 5 [0x40100"), "{}", rt::report(0x234_0000));
    assert!(rt::report(0x234_0000).ends_with("], heap top 0x2340000"));
}
