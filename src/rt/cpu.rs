//! The guest CPU record, alone so that its layout can be checked for any target: the machine
//! code (64-bit) and the translated code (wasm32) read its fields by the same offsets.

/// Guest CPU state shared by all recompiled functions. Generated code keeps registers and
/// flags in its own variables and stores them here around calls, returns and jumps out.
#[repr(C)]
pub struct Cpu {
    /// eax ecx edx ebx esp ebp esi edi
    pub r: [u32; 8],
    pub cf: u8,
    pub pf: u8,
    pub zf: u8,
    pub sf: u8,
    pub of: u8,
    pub df: u8,
    pub _pad: [u8; 2],
    /// guest address of the thread information block
    pub fs_base: u32,
    pub _pad2: u32,
    /// host address of guest address 0
    pub mem: *mut u8,
    #[cfg(target_pointer_width = "32")]
    pub _pad3: u32,
    /// address of the foreign call in progress (see `rt_lookup`)
    pub foreign: u32,
    /// x87 registers: ST(i) is `st[(top + i) & 7]`. Doubles: the CRT sets 53-bit precision.
    pub st: [f64; 8],
    /// The integer a `fild qword` loaded into a slot and the bits of the double it became:
    /// while the slot still holds that double, `fistp qword` stores the integer, so the
    /// FPU memcpy idiom (fild/fistp qword) keeps all 64 bits.
    pub st_int: [i64; 8],
    pub st_int_of: [u64; 8],
    pub top: u32,
    /// x87 status word without TOP (condition codes C0-C3, exception bits) and control word
    pub fsw: u16,
    pub fcw: u16,
    /// MMX registers (their aliasing with the x87 registers is not modelled)
    pub mm: [u64; 8],
    /// Nonzero: guest code returns all the way out (generated code checks it after every
    /// call). Set by an `Event` handler.
    pub stop: u32,
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(offset_of!(Cpu, fs_base) == 40);
    assert!(offset_of!(Cpu, mem) == 48);
    assert!(offset_of!(Cpu, foreign) == 56);
    assert!(offset_of!(Cpu, st) == 64);
    assert!(offset_of!(Cpu, top) == 256);
    assert!(offset_of!(Cpu, mm) == 264);
    assert!(offset_of!(Cpu, stop) == 328);
    assert!(size_of::<Cpu>() == 336);
};
