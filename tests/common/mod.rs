//! The test harness: x86 snippets assembled with iced's code_asm become a tiny program at
//! 0x401000 that is recompiled like the game's code and called with guest memory set up.

#![allow(dead_code)]

/// With the `translate` feature every `Guest::call` also runs the translated module, on the
/// same guest memory, and both must end the same.
#[cfg(feature = "translate")]
pub mod translated;

use fcop::discover::{Code, Program};
use fcop::image::{Image, Section};
use fcop::jit::{Compiled, compile};
use fcop::rt::{Cpu, ESP, Memory};
use fcop::smc::Smc;
use iced_x86::IcedError;
use iced_x86::code_asm::CodeAssembler;

pub const TEXT: u32 = 0x401000;
const STACK_LO: u32 = 0x0010_0000;
const STACK_HI: u32 = 0x0020_0000;
pub const SCRATCH: u32 = 0x0100_0000;
const RET_MAGIC: u32 = 0x7ffe_0000;

pub type Snippet = fn(&mut CodeAssembler) -> Result<(), IcedError>;

pub struct Guest {
    c: Compiled,
    pub mem: Memory,
    pub smc: Smc,
    addr: Vec<u32>,
    /// length of the code
    code: u32,
    #[cfg(feature = "translate")]
    module: std::cell::RefCell<translated::Runner>,
}

impl Guest {
    /// Recompile the snippets; snippet k is called with `call(k, ...)`.
    pub fn new(snippets: &[(&str, Snippet)]) -> Guest {
        let (img, ranges) = assemble(snippets);
        Guest::from_image(img, ranges)
    }

    /// Recompile an image built by hand (the fuzz test's).
    pub fn from_image(img: Image, ranges: Vec<(u32, u32, String)>) -> Guest {
        Guest::from_image_at(img, ranges, 0)
    }

    /// As `from_image`, the translated module's guest at `guest_base` of its linear memory
    /// (0: the guest's own memory).
    pub fn from_image_at(img: Image, ranges: Vec<(u32, u32, String)>, guest_base: u32) -> Guest {
        #[cfg(not(feature = "translate"))]
        let _ = guest_base;
        let n = img.data.len() as u32;
        let mut code = Code::new(&img);
        let prog = Program::build(&mut code, &ranges);
        // code that writes its own fields is recompiled like the game's renderer
        let smc = Smc::find(&prog, &mut code);
        let c = compile(&prog, &smc, &mut code, &[]);
        assert_eq!(c.stats.complete, ranges.len(), "not supported: {:?}", c.stats.missing);
        let mem = Memory::reserve();
        // before anything is written: the engine clears the memory it is given
        #[cfg(feature = "translate")]
        let module = {
            let opts = fcop::translate::Options { guest_base, table_base: 0, ..Default::default() };
            let t = fcop::translate::translate(&prog, &smc, &mut code, &[], &opts).unwrap_or_else(|e| panic!("translate: {e}"));
            std::cell::RefCell::new(if guest_base == 0 { translated::Runner::shared(&mem, &t) } else { translated::Runner::own_memory(&t) })
        };
        mem.map(TEXT, TEXT + n);
        mem.slice(TEXT, n as usize).copy_from_slice(&img.data);
        mem.map(STACK_LO, STACK_HI);
        mem.map(SCRATCH, SCRATCH + 0x1000);
        Guest {
            c,
            mem,
            addr: ranges.iter().map(|r| r.0).collect(),
            smc,
            code: n,
            #[cfg(feature = "translate")]
            module,
        }
    }

    /// cdecl call of snippet `k` with dword arguments; returns the CPU afterwards.
    pub fn call(&self, k: usize, args: &[u32]) -> Cpu {
        let mut cpu = Cpu::new(&self.mem);
        let mut top = STACK_HI - 0x100;
        for &a in args.iter().rev() {
            top -= 4;
            self.mem.wr32(top, a);
        }
        top -= 4;
        self.mem.wr32(top, RET_MAGIC);
        cpu.r[ESP] = top;
        #[cfg(not(feature = "translate"))]
        self.c.call(&mut cpu, self.addr[k]);
        #[cfg(feature = "translate")]
        self.both(&mut cpu, self.addr[k]);
        cpu
    }

    /// The memory the tests use: code, the top of the stack, scratch.
    #[cfg(feature = "translate")]
    fn places(&self) -> [(u32, u32); 3] {
        [(TEXT, self.code), (STACK_HI - 0x1_0000, 0x1_0000), (SCRATCH, 0x1000)]
    }

    #[cfg(feature = "translate")]
    fn regions(&self) -> Vec<Vec<u8>> {
        self.places().iter().map(|&(a, n)| self.mem.slice(a, n as usize).to_vec()).collect()
    }

    #[cfg(feature = "translate")]
    fn restore(&self, saved: &[Vec<u8>]) {
        for (bytes, a) in saved.iter().zip([TEXT, STACK_HI - 0x1_0000, SCRATCH]) {
            self.mem.slice(a, bytes.len()).copy_from_slice(bytes);
        }
    }

    /// Run the machine code, then the translated module from the same start; both must end alike.
    #[cfg(feature = "translate")]
    fn both(&self, cpu: &mut Cpu, addr: u32) {
        let before = self.regions();
        let mut second: Cpu = unsafe { std::ptr::read(cpu) };
        self.c.call(cpu, addr);
        let native = self.regions();
        let mut module = self.module.borrow_mut();
        let base = module.guest_base;
        let translated = if base == 0 {
            self.restore(&before);
            module.call(&mut second, addr);
            self.regions()
        } else {
            for (bytes, (a, _)) in before.iter().zip(self.places()) {
                module.write(base + a, bytes);
            }
            module.call(&mut second, addr);
            self.places().iter().map(|&(a, n)| module.bytes()[(base + a) as usize..][..n as usize].to_vec()).collect()
        };
        assert_eq!(state(cpu), state(&second), "registers differ after {addr:#x} (machine code left, translated right)");
        assert!(native == translated, "memory differs after {addr:#x}");
    }
}


/// Everything of the CPU record but the host pointer.
pub fn state(c: &Cpu) -> impl PartialEq + std::fmt::Debug + use<> {
    (c.r, [c.cf, c.pf, c.zf, c.sf, c.of, c.df], c.top, c.fsw, c.fcw, c.st.map(f64::to_bits), c.st_int, c.st_int_of, c.mm, c.stop, c.foreign)
}

/// The snippets translated as the tool does it.
#[cfg(feature = "translate")]
pub fn translated(snippets: &[(&str, Snippet)], hooks: &[u32], opts: &fcop::translate::Options) -> Result<fcop::translate::Translated, fcop::translate::Error> {
    let (img, ranges) = assemble(snippets);
    let mut code = Code::new(&img);
    let prog = Program::build(&mut code, &ranges);
    let smc = Smc::find(&prog, &mut code);
    fcop::translate::translate(&prog, &smc, &mut code, hooks, opts)
}

/// The snippets as a program's image at 0x401000, and each one's range.
pub fn assemble(snippets: &[(&str, Snippet)]) -> (Image, Vec<(u32, u32, String)>) {
    let mut data = Vec::new();
    let mut ranges = Vec::new();
    for &(name, f) in snippets {
        let at = TEXT + data.len() as u32;
        let mut a = CodeAssembler::new(32).unwrap();
        f(&mut a).unwrap();
        data.extend(a.assemble(at as u64).unwrap());
        ranges.push((at, TEXT + data.len() as u32, name.to_string()));
        data.resize(data.len().next_multiple_of(16), 0xcc);
    }
    let n = data.len() as u32;
    let img = Image { data, base: 0x400000, entry: TEXT, sections: vec![Section { name: ".text".into(), va: TEXT, vsize: n, raw: 0, rsize: n }] };
    (img, ranges)
}

/// The snippets lifted for the translator (the browser's target).
#[cfg(feature = "translate")]
pub fn lifted(snippets: &[(&str, Snippet)]) -> fcop::translate::Lifted {
    let (img, ranges) = assemble(snippets);
    let mut code = Code::new(&img);
    let prog = Program::build(&mut code, &ranges);
    let smc = Smc::find(&prog, &mut code);
    fcop::translate::lift_program(&prog, &smc, &mut code, &[], &Default::default())
}

pub fn dbl(x: f64) -> [u32; 2] {
    let b = x.to_bits();
    [b as u32, (b >> 32) as u32]
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// doubles of every kind: specials, small integers and halves, any bit pattern
    pub fn f64(&mut self) -> f64 {
        const SPECIAL: [f64; 10] = [0.0, -0.0, 1.0, -1.0, 0.5, 2.5, -2.5, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
        match self.next() % 4 {
            0 => SPECIAL[(self.next() % 10) as usize],
            1 => ((self.next() % 2001) as f64 - 1000.0) / 2.0,
            2 => ((self.next() >> 11) as f64 - (1u64 << 52) as f64) * 2f64.powi((self.next() % 80) as i32 - 40),
            _ => f64::from_bits(self.next()),
        }
    }
}

