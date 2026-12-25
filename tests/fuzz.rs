//! Random x86 snippets, run as machine code and as the translated module (`Guest::call` does
//! both and compares registers, flags, x87 state and memory). Seed from `FUZZ_SEED`.
#![cfg(feature = "translate")]

mod common;

use common::{Guest, Rng, SCRATCH, TEXT};
use fcop::image::{Image, Section};
use iced_x86::IcedError;
use iced_x86::code_asm::*;

const SNIPPETS: usize = 600;
const INPUTS: usize = 25;
const DATA: u32 = 0x1000;

fn instruction(a: &mut CodeAssembler, r: &mut Rng) -> Result<(), IcedError> {
    let full = [eax, ecx, edx, ebx, esi, edi];
    let half = [ax, cx, dx, bx, si, di];
    let low8 = [al, cl, dl, bl, ah, ch, dh, bh];
    let mut pick = |n: u64| (r.next() % n) as usize;
    let (x, y, z) = (full[pick(6)], full[pick(6)], full[pick(6)]);
    let (x16, y16) = (half[pick(6)], half[pick(6)]);
    let (x8, y8) = (low8[pick(8)], low8[pick(8)]);
    let at = SCRATCH + 4 * pick(64) as u32;
    let (m32, m16, m8) = (dword_ptr(at), word_ptr(at + pick(3) as u32), byte_ptr(at + pick(4) as u32));
    let imm: u32 = match pick(4) {
        0 => [0, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff][pick(11)],
        1 => pick(32) as u32,
        _ => pick(1 << 32) as u32,
    };
    let count = pick(34) as u32;

    macro_rules! binary {
        ($op:ident) => {
            match pick(9) {
                0 => a.$op(x, y)?,
                1 => a.$op(x, imm as i32)?,
                2 => a.$op(x, m32)?,
                3 => a.$op(m32, y)?,
                4 => a.$op(x16, y16)?,
                5 => a.$op(x16, (imm & 0x7fff) as i32)?,
                6 => a.$op(m16, y16)?,
                7 => a.$op(x8, y8)?,
                _ => a.$op(m8, (imm & 0x7f) as i32)?,
            }
        };
    }
    macro_rules! unary {
        ($op:ident) => {
            match pick(5) {
                0 => a.$op(x)?,
                1 => a.$op(m32)?,
                2 => a.$op(x16)?,
                3 => a.$op(x8)?,
                _ => a.$op(m8)?,
            }
        };
    }
    macro_rules! shift {
        ($op:ident) => {
            match pick(6) {
                0 => a.$op(x, count & 31)?,
                1 => a.$op(x, cl)?,
                2 => a.$op(x16, count & 31)?,
                3 => a.$op(x16, cl)?,
                4 => a.$op(x8, count & 31)?,
                _ => a.$op(x8, cl)?,
            }
        };
    }
    macro_rules! conditional {
        ($($set:ident $cmov:ident $jcc:ident),*) => {{
            let k = pick([$(stringify!($set)),*].len() as u64);
            let how = pick(3);
            let mut n = 0;
            $(
                if n == k {
                    match how {
                        0 => a.$set(x8)?,
                        1 => a.$cmov(x, y)?,
                        _ => {
                            let mut over = a.create_label();
                            a.$jcc(over)?;
                            a.add(x, y)?;
                            a.set_label(&mut over)?;
                            a.nop()?;
                        }
                    }
                }
                n += 1;
            )*
            let _ = n;
        }};
    }

    match pick(41) {
        0 => binary!(add),
        1 => binary!(adc),
        2 => binary!(sub),
        3 => binary!(sbb),
        4 => binary!(and),
        5 => binary!(or),
        6 => binary!(xor),
        7 => binary!(cmp),
        8 => binary!(mov),
        9 => unary!(inc),
        10 => unary!(dec),
        11 => unary!(neg),
        12 => unary!(not),
        13 => shift!(shl),
        14 => shift!(shr),
        15 => shift!(sar),
        16 => shift!(rol),
        17 => shift!(ror),
        18 => shift!(rcl),
        19 => shift!(rcr),
        20 => match pick(4) {
            0 => a.shld(x, y, count & 31)?,
            1 => a.shrd(x, y, count & 31)?,
            2 => a.shld(x, y, cl)?,
            _ => a.shrd(x, y, cl)?,
        },
        21 => match pick(6) {
            0 => a.mul(x)?,
            1 => a.imul(x)?,
            2 => a.imul_2(x, y)?,
            3 => a.imul_3(x, y, imm as i32)?,
            4 => a.mul(x8)?,
            _ => a.imul(x8)?,
        },
        22 => {
            // never by zero, never a quotient that does not fit
            a.push(ebx)?;
            a.mov(ebx, y)?;
            a.and(ebx, 0x7f)?;
            a.or(ebx, 1)?;
            match pick(4) {
                0 => {
                    a.xor(edx, edx)?;
                    a.div(ebx)?;
                }
                1 => {
                    a.cdq()?;
                    a.idiv(ebx)?;
                }
                2 => {
                    a.xor(edx, edx)?;
                    a.div(bx)?;
                }
                _ => {
                    a.and(eax, 0x3f)?;
                    a.div(bl)?;
                }
            }
            a.pop(ebx)?;
        }
        23 => match pick(6) {
            0 => a.movzx(x, y8)?,
            1 => a.movzx(x, y16)?,
            2 => a.movsx(x, y8)?,
            3 => a.movsx(x, y16)?,
            4 => a.movsx(x16, y8)?,
            _ => a.movzx(x, m8)?,
        },
        24 => a.lea(x, ptr(y + z * [1, 2, 4, 8][pick(4)] + imm as i32))?,
        25 => a.bswap(x)?,
        26 => match pick(6) {
            0 => a.bt(x, y)?,
            1 => a.bts(x, count & 31)?,
            2 => a.btr(x, y)?,
            3 => a.btc(x, count & 31)?,
            4 => a.bt(x, count & 31)?,
            _ => a.bts(x, y)?,
        },
        27 | 28 => conditional!(seto cmovo jo, setb cmovb jb, sete cmove je, setbe cmovbe jbe, sets cmovs js, setp cmovp jp, setl cmovl jl, setle cmovle jle, setne cmovne jne, setae cmovae jae),
        29 => match pick(7) {
            0 => a.cdq()?,
            1 => a.cwd()?,
            2 => a.cbw()?,
            3 => a.cwde()?,
            4 => a.sahf()?,
            5 => a.lahf()?,
            _ => a.cmc()?,
        },
        30 => match pick(3) {
            0 => a.stc()?,
            1 => a.clc()?,
            _ => a.test(x, y)?,
        },
        31 => {
            a.push(x)?;
            a.pop(y)?;
        }
        32 => a.xchg(x, y)?,
        33 => a.xchg(x8, y8)?,
        34 | 35 => {
            // a short loop: values go round through the block parameters
            let mut top = a.create_label();
            a.mov(dword_ptr(SCRATCH + DATA - 4), 2 + pick(3) as i32)?;
            a.set_label(&mut top)?;
            a.add(x, y)?;
            a.rol(x, 5)?;
            a.xor(y, m32)?;
            a.dec(dword_ptr(SCRATCH + DATA - 4))?;
            a.jne(top)?;
        }
        36 => {
            a.fild(m32)?;
            a.fild(dword_ptr(at ^ 4))?;
            match pick(4) {
                0 => a.faddp(st1, st0)?,
                1 => a.fmulp(st1, st0)?,
                2 => a.fsubp(st1, st0)?,
                _ => a.fdivp(st1, st0)?,
            }
            match pick(3) {
                0 => a.fistp(m32)?,
                1 => a.fstp(qword_ptr(at & !7))?,
                _ => a.fstp(m32)?,
            }
        }
        37 => {
            a.fld(m32)?;
            a.fcomp(dword_ptr(at ^ 4))?;
            a.fnstsw(ax)?;
        }
        38 => {
            a.fld(qword_ptr(at & !7))?;
            match pick(3) {
                0 => a.fsqrt()?,
                1 => a.fabs()?,
                _ => a.frndint()?,
            }
            a.fstp(qword_ptr(at & !7))?;
        }
        39 => {
            // floats as they lie in memory, payload NaNs among them, through arithmetic. The
            // other operand is an integer, never a NaN: which of two NaNs an add or a multiply
            // keeps is left open by WebAssembly, and compilers swap the operands
            a.fld(m32)?;
            a.fild(dword_ptr(at ^ 4))?;
            match pick(4) {
                0 => a.faddp(st1, st0)?,
                1 => a.fsubp(st1, st0)?,
                2 => a.fmulp(st1, st0)?,
                _ => a.fdivp(st1, st0)?,
            }
            a.fstp(m32)?;
        }
        _ => a.test(x8, (imm & 0xff) as i32)?,
    }
    Ok(())
}

#[test]
fn random_instructions_run_alike() {
    fuzz(0);
}

/// The offset the tool ships with: the module's memory is its own, the guest at `GUEST_BASE`.
#[test]
fn random_instructions_run_alike_at_the_shipped_guest_base() {
    fuzz(fcop::rt::layout::GUEST_BASE);
}

fn fuzz(guest_base: u32) {
    let seed: u64 = std::env::var("FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x1234_5678_9abc_def1);
    let mut r = Rng(seed);
    let mut data = Vec::new();
    let mut ranges = Vec::new();
    for k in 0..SNIPPETS {
        let at = TEXT + data.len() as u32;
        let mut a = CodeAssembler::new(32).unwrap();
        // the input registers
        a.mov(eax, dword_ptr(esp + 4)).unwrap();
        a.mov(ecx, dword_ptr(esp + 8)).unwrap();
        a.mov(edx, dword_ptr(esp + 12)).unwrap();
        a.mov(ebx, dword_ptr(esp + 16)).unwrap();
        a.mov(esi, dword_ptr(esp + 20)).unwrap();
        a.mov(edi, dword_ptr(esp + 24)).unwrap();
        for _ in 0..10 {
            instruction(&mut a, &mut r).unwrap_or_else(|e| panic!("assembling: {e}"));
        }
        a.ret().unwrap();
        data.extend(a.assemble(at as u64).unwrap());
        ranges.push((at, TEXT + data.len() as u32, format!("s{k}")));
        data.resize(data.len().next_multiple_of(16), 0xcc);
    }
    let n = data.len() as u32;
    let img = Image { data, base: 0x400000, entry: TEXT, sections: vec![Section { name: ".text".into(), va: TEXT, vsize: n, raw: 0, rsize: n }] };
    let g = Guest::from_image_at(img, ranges, guest_base);

    // edge values: integers, floats, NaNs with payloads (quiet, signalling, negative)
    let edges = [0u32, 1, 2, 0x7f, 0x80, 0xff, 0x100, 0x7fff, 0x8000, 0xffff, 0x10000, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffff, 0x3f80_0000, 0x7f80_0000, 0x7fc0_0000, 0x7f80_0001, 0xffc0_0000, 0x7ff0_0000, 0xfff8_0001];
    let mut calls = 0;
    for k in 0..SNIPPETS {
        for _ in 0..INPUTS {
            let value = |r: &mut Rng| if r.next() % 3 == 0 { edges[(r.next() % edges.len() as u64) as usize] } else { r.next() as u32 };
            let args: Vec<u32> = (0..6).map(|_| value(&mut r)).collect();
            for i in 0..DATA / 4 {
                g.mem.wr32(SCRATCH + 4 * i, value(&mut r));
            }
            g.call(k, &args);
            calls += 1;
        }
    }
    println!("fuzz seed {seed:#x}: {calls} calls compared");
}
