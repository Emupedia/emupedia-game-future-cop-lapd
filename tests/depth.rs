//! Modules for `wasm/tools/depth.mjs`: a function that calls itself `n` times, with more or less
//! work (and so more or fewer locals, larger frames in the engine) before each call. Written to
//! Cargo's temporary folder for tests.
#![cfg(feature = "translate")]

mod common;

use common::*;
use fcop::translate::Options;
use iced_x86::IcedError;
use iced_x86::code_asm::*;
use std::path::Path;

/// `recurse(n)` with `PAIRS` pairs of work before each call.
fn recurse<const PAIRS: usize>(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut top = a.create_label();
    let mut out = a.create_label();
    a.set_label(&mut top)?;
    a.mov(ecx, dword_ptr(esp + 4))?;
    a.test(ecx, ecx)?;
    a.jz(out)?;
    a.dec(ecx)?;
    for _ in 0..PAIRS {
        a.add(eax, ebx)?;
        a.xor(eax, ecx)?;
    }
    a.push(ecx)?;
    a.call(top)?;
    a.add(esp, 4)?;
    a.set_label(&mut out)?;
    a.ret()?;
    Ok(())
}

#[test]
#[ignore = "writes modules for wasm/tools/depth.mjs"]
fn write_the_depth_modules() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("depth");
    std::fs::create_dir_all(&dir).unwrap();
    for (pairs, snippet) in [(0, recurse::<0> as Snippet), (200, recurse::<200>), (2000, recurse::<2000>)] {
        let t = translated(&[("recurse", snippet)], &[], &Options { guest_base: 0, table_base: 0, ..Default::default() }).unwrap();
        std::fs::write(dir.join(format!("depth-{pairs}.wasm")), &t.wasm).unwrap();
        let about = format!("{{\"pairs\": {pairs}, \"locals\": {}, \"slot\": {}, \"slots\": {}}}", t.report.max_locals, t.slots[&TEXT], t.foreign_slot + 1);
        std::fs::write(dir.join(format!("depth-{pairs}.json")), about).unwrap();
    }
    println!("{}", dir.display());
}
