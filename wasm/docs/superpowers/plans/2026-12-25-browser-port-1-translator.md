# Browser Port, Plan 1: The Translator Build Tool – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A native build tool that turns the US `FCopLAPD.exe` into a WebAssembly module whose functions behave like the machine code, plus the two measurements that decide how the runtime is built.

**Architecture:** The existing lifter gets a second target (32-bit pointers, guest memory in linear memory). A new `translate` module takes the lifted Cranelift IR, cleans it up and writes WebAssembly. The game's native build is unchanged; everything new sits behind the `translate` feature, a new enum value or an environment switch.

**Tech Stack:** Rust 2024, cranelift-codegen 0.137 (with `pulley` as the 32-bit target of the optimize pass), wasm-encoder 0.264, wasmi 2.0 (tests), Node 24 (V8).

**Spec:** `wasm/docs/superpowers/specs/2026-12-25-browser-port-design.md`

## Scope

This is step 1 of the design's "Order of work". Later plans are written after it, because their
choices depend on what it measures: 2 runtime, threads and main menu (and merging the two
modules into one file, which depends on the runtime's function table); 3 a mission on WebGL2;
4 sound, videos, input, saves, the comparison of real play; 5 the page and publishing; 6 effects.

## Global Constraints

- Native builds behave exactly as before. `cargo test --release` passes after every task.
- Changes to existing files stay small, so that upstream changes keep merging.
- Never commit the EXE, translated output or anything else derived from it. Output goes to `wasm/build/` (git-ignored).
- Only the US EXE: SHA-256 `2dcdd1e78b99947d125712e1a159548e6f5f3929020c29af9e156314ed1c7e5e`.
- A module Chrome or Edge 137+ accepts: at most 50,000 locals in a function.
- New code that only the tool needs is behind the Cargo feature `translate`; test files and `tests/common` helpers that need it are gated with `cfg(feature = "translate")`, so that plain `cargo test --release` still passes.
- Work on the branch `wasm-port`; commit after each task, in the repository's sentence-style messages.

## Review Focus

1. A jump that reaches a jump table's `jmp` without passing its range check: the table must not count as complete (Task 3).
2. Another EXE (German, French, anything else) given to the tool: a clear message and no output (Task 6).
3. A function over 50,000 locals: the tool fails and names it, it does not write a module the browser rejects (Task 5).
4. Division by zero in translated code: the game's trap handler, as natively, not a WebAssembly trap that stops the page (Task 5).
5. NaNs with payloads through the x87 and memory: the same bits as the machine code (Task 5).

## Files

| File | Holds |
|---|---|
| `src/rt/cpu.rs` (new) | `Cpu`, alone, with its layout asserted |
| `src/lift.rs`, `src/lift/x87.rs` | the second target |
| `src/discover.rs` | which jump tables are proven complete |
| `src/translate/mod.rs` (new) | lifting the whole program, `translate()`, the report |
| `src/translate/shape.rs` (new) | how a function's blocks nest |
| `src/translate/emit.rs` (new) | one function's WebAssembly body |
| `src/translate/module.rs` (new) | imports, table, sections |
| `src/bin/translate.rs` (new) | the command line |
| `wasm/tools/*.mjs` (new) | checks that need V8 |

---

### Task 1: One `Cpu` layout for both targets

**Files:**
- Create: `src/rt/cpu.rs`, `tests/layout.rs`
- Modify: `src/rt.rs` (move `Cpu` out, `mod cpu; pub use cpu::Cpu;`, `Cpu::new` stays in `rt.rs`)

**Interfaces:**
- Produces: `rt::Cpu`, the same on x86-64 and wasm32: `r` at 0, `fs_base` 40, `mem` 48, `foreign` 56, `st` 64, `top` 256, `mm` 264, `stop` 328, size 336. `src/rt/cpu.rs` compiles on its own (no `use crate`).

- [ ] **Step 1:** Move `Cpu` unchanged into `src/rt/cpu.rs` and add there
  ```rust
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
  ```
- [ ] **Step 2:** Write `tests/layout.rs`:
  ```rust
  #[test]
  fn cpu_layout_holds_on_wasm32() {
      let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("libcpu.rlib");
      let status = std::process::Command::new("rustc")
          .args(["--edition", "2024", "--crate-type", "lib", "--target", "wasm32-unknown-unknown", "-o"])
          .arg(&out)
          .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rt/cpu.rs"))
          .status()
          .unwrap();
      assert!(status.success());
  }
  ```
- [ ] **Step 3:** Run `cargo test --release --test layout`. Expected: FAIL, the assertion `offset_of!(Cpu, mem) == 48` (it is 44 on wasm32).
- [ ] **Step 4:** Add padding: `pub _pad2: u32` after `fs_base`; `#[cfg(target_pointer_width = "32")] pub _pad3: u32` after `mem`; set both in `Cpu::new`.
- [ ] **Step 5:** Run `cargo test --release`. Expected: all pass, `cpu_layout_holds_on_wasm32` among them.
- [ ] **Step 6:** Commit: `git add src/rt.rs src/rt/cpu.rs tests/layout.rs && git commit -m "Cpu: the same layout on 32 and 64 bit, asserted"`

### Task 2: The lifter's second target

**Files:**
- Modify: `src/lift.rs`, `src/lift/x87.rs`, `src/jit.rs` (pass `GuestMemory::Host`), `Cargo.toml`
- Create: `src/translate/mod.rs`, `tests/translate_lift.rs`
- Modify: `src/lib.rs` (`#[cfg(feature = "translate")] pub mod translate;`)

**Interfaces:**
- Produces, in `lift`:
  ```rust
  #[derive(Clone, Copy, PartialEq)]
  pub enum GuestMemory { Host, Linear { base: u32 } }
  // Lifter::new(b, f, prog, smc, refs, get_fn, cfg, memory: GuestMemory)
  // Refs gets: pub countdown: Option<GlobalValue>   (Linear only)
  ```
- Produces, in `translate`:
  ```rust
  pub struct Options { pub guest_base: u32, pub table_base: u32, pub optimize: bool, pub max_locals: usize }
  // Default: guest_base 0x1_0000, table_base 0x1_0000, optimize true, max_locals 50_000
  pub const HELPERS: [&str; 11]; // rt_lookup rt_foreign rt_unimpl rt_trap rt_string rt_cpuid rt_rdtsc rt_x87 rt_yield rt_fpu_round rt_hook
  pub struct Lifted {
      pub funcs: Vec<ir::Function>,          // in table order: hook stubs included, the outside-call stub last
      pub slot_of: BTreeMap<u32, u32>,       // guest address -> position in funcs
      pub hooked: Vec<(u32, u32)>,           // address order: (address, position of the original)
      pub foreign: u32,                      // position of the outside-call stub
      pub missing: BTreeMap<String, usize>,
  }
  pub fn lift_program(prog: &Program, smc: &Smc, code: &mut Code, hooks: &[u32], opts: &Options) -> Lifted
  ```
  External names in the IR: namespace 0 index = `HELPERS` number, namespace 1 index = position in `funcs`, namespace 2: 0 the yield flag, 1 the countdown. No `cranelift-module` is needed.
- `Cargo.toml`: `[features] translate = ["cranelift-codegen/pulley", "dep:wasm-encoder"]`, `wasm-encoder = { version = "0.264", optional = true }`, dev-dependency `wasmi = "2.0"`.

What `Linear` changes: pointers are 32 bits (`cfg.pointer_width` `U32`), so the CPU pointer and the signatures are `i32`; `host(a)` is `a + base` with no load of `Cpu::mem`; the x87 slot address uses the pointer type; no `FCOP_COUNT`; a loop head takes one off the countdown word and calls `rt_yield` when it reaches zero or the yield flag is set (the host refills the word).

- [ ] **Step 1:** Write `tests/translate_lift.rs`. A helper `lifted` in `tests/common` builds `Program`/`Smc` from snippets as `Guest::new` does and returns `lift_program`'s result. The snippet loads from memory, stores to it, and does `fild` and `fstp`.
  ```rust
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
  ```
- [ ] **Step 2:** Run `cargo test --release --features translate --test translate_lift`. Expected: FAIL to compile, `lift_program` not found.
- [ ] **Step 3:** Implement `GuestMemory`, the `Linear` branches and `lift_program`.
- [ ] **Step 4:** Run `cargo test --release --features translate`. Expected: all pass.
- [ ] **Step 5:** Commit: `git add -A src tests Cargo.toml Cargo.lock && git commit -m "Lifter: a 32-bit target with the guest in linear memory"`

### Task 3: Jump tables that are proven complete

**Files:**
- Modify: `src/discover.rs` (`Func`), `src/lift.rs` (jump-table arm)
- Create: `tests/jumptable.rs`

**Interfaces:**
- Produces: `Func::proven: HashSet<u32>` — addresses of `jmp [index*4 + table]` instructions whose table covers every index that can reach them.

A table is proven when the instructions just before the `jmp` are `cmp index, N` + `ja` (N+1 entries needed) or `jae` (N needed), or `and index, mask` (mask+1 needed), the table has that many, and no jump enters between the check and the `jmp`. In `Linear` mode a proven table's miss leaves the function (`exit_to`) instead of `jump_dyn`; otherwise, and always in `Host` mode, nothing changes.

- [ ] **Step 1:** Write `tests/jumptable.rs`, with `program(bytes)` building the `Program` as `Guest::new` does, from raw bytes (`a.db`) for a snippet at `0x401000`:
  `8b 44 24 04` (mov eax,[esp+4]), `83 f8 02` (cmp eax,2), `77 19` (ja 0x401022), `ff 24 85 28 10 40 00` (jmp [eax*4+0x401028]), three cases `b8 0a|14|1e 00 00 00 c3`, default `b8 63 00 00 00 c3`, table `10 10 40 00 16 10 40 00 1c 10 40 00`.
  ```rust
  #[test]
  fn a_range_checked_table_is_proven() {
      assert!(program(SWITCH).fns[&TEXT].proven.contains(&0x401009));
  }
  #[test]
  fn an_unchecked_table_is_not_proven() {       // cmp and ja replaced by five nops
      assert!(program(UNCHECKED).fns[&TEXT].proven.is_empty());
  }
  #[test]
  fn a_mask_wider_than_the_table_is_not_proven() { // and eax,3 + two nops, three entries
      assert!(program(WIDE_MASK).fns[&TEXT].proven.is_empty());
  }
  #[test]
  fn a_jump_past_the_check_is_not_proven() {    // default: `b8 63 00 00 00 eb e0` (jmp 0x401009), three nops, table at 0x40102c
      assert!(program(BYPASS).fns[&TEXT].proven.is_empty());
  }
  #[test]
  fn the_switch_still_switches() {
      let g = Guest::new(&[("switch", switch as Snippet)]);
      for (n, want) in [(0, 10), (1, 20), (2, 30), (3, 99), (u32::MAX, 99)] {
          assert_eq!(g.call(0, &[n]).r[EAX], want);
      }
  }
  ```
- [ ] **Step 2:** Run `cargo test --release --test jumptable`. Expected: FAIL to compile, no field `proven`.
- [ ] **Step 3:** Implement the analysis in `discover.rs` (mask and `jae` forms included) and the `Linear` branch in the lifter.
- [ ] **Step 4:** Run `cargo test --release --features translate`. Expected: all pass.
- [ ] **Step 5:** Commit: `git add src/discover.rs src/lift.rs tests/jumptable.rs && git commit -m "Discovery: jump tables proven complete by their range check"`

### Task 4: How a function's blocks nest

**Files:**
- Create: `src/translate/shape.rs` (with its unit tests)

**Interfaces:**
- Consumes: `ir::Function`.
- Produces:
  ```rust
  pub struct Shape {
      pub order: Vec<Block>,                    // reachable blocks, reverse postorder
      pub rpo: HashMap<Block, usize>,
      pub children: HashMap<Block, Vec<Block>>, // dominator tree
      pub merge: HashSet<Block>,                // two or more forward edges in, or a br_table target
      pub header: HashSet<Block>,               // target of a back edge
      pub reducible: bool,                      // every back edge's target dominates its source
  }
  pub fn shape(f: &Function) -> Shape
  ```

- [ ] **Step 1:** Write the tests, with a helper `graph(successors: &[&[usize]]) -> Function` (no successor: return; one: jump; two: brif on a constant).
  ```rust
  #[test]
  fn a_diamond_has_one_merge() {
      let s = shape(&graph(&[&[1, 2], &[3], &[3], &[]]));
      assert_eq!((s.merge.len(), s.header.len(), s.reducible), (1, 0, true));
  }
  #[test]
  fn a_loop_has_one_header() {
      let s = shape(&graph(&[&[1], &[1, 2], &[]]));
      assert_eq!((s.header.len(), s.reducible), (1, true));
  }
  #[test]
  fn a_loop_with_two_entries_cannot_nest() {
      assert!(!shape(&graph(&[&[1, 2], &[2], &[1, 3], &[]])).reducible);
  }
  ```
- [ ] **Step 2:** Run `cargo test --release --features translate shape`. Expected: FAIL to compile, `shape` not found.
- [ ] **Step 3:** Implement `shape` (dominators by Cooper–Harvey–Kennedy; iterative, not recursive).
- [ ] **Step 4:** Run `cargo test --release --features translate shape`. Expected: 3 passed.
- [ ] **Step 5:** Commit: `git add src/translate && git commit -m "Translate: how a function's blocks nest"`

### Task 5: Writing the module, compared with the machine code

**Files:**
- Create: `src/translate/emit.rs`, `src/translate/module.rs`, `tests/common/translated.rs`, `tests/fuzz.rs`, `tests/translated.rs`
- Modify: `src/translate/mod.rs`, `tests/common/mod.rs`

**Interfaces:**
- Consumes: `lift_program`, `shape`, `Options`.
- Produces:
  ```rust
  pub struct Translated {
      pub wasm: Vec<u8>,
      pub slots: BTreeMap<u32, u32>,   // guest address -> table slot (table_base + position)
      pub foreign_slot: u32,
      pub hooked: Vec<(u32, u32)>,     // address order: (address, slot of the original)
      pub report: Report,
  }
  pub struct Report { pub functions: usize, pub instructions: usize, pub tables: usize, pub proven: usize,
                      pub tangled: Vec<u32>, pub max_locals: usize, pub missing: BTreeMap<String, usize> }
  pub enum Error { TooManyLocals { addr: u32, locals: usize }, Unhandled { addr: u32, what: String } }
  pub fn translate(prog: &Program, smc: &Smc, code: &mut Code, hooks: &[u32], opts: &Options) -> Result<Translated, Error>
  ```
- The module's imports, all from `env`: `memory`; `table` (funcref); the functions of `HELPERS` with wasm32 signatures (`rt_lookup (i32 cpu, i32 address) -> i32 slot`, `rt_fpu_round (i32, f64, f64, i32) -> f64`, the rest `(i32 cpu, i32...)`); globals `rt_poll` and `rt_countdown` (`i32`, the addresses of the two words). It fills the table from `i32.const table_base` and exports `enter(i32 cpu, i32 slot)`.

How the writer works:
- One function per IR function, one local per value; `i8`/`i16` values are kept zero-extended.
- `optimize`: `Context::optimize` with the `pulley32` target first. It produces operations the lifter never does (`smin smax umin umax iabs bitselect clz ctz`, `umulhi`/`smulhi` on `i64`): all are written.
- `return_call` and `return_call_indirect` stay tail calls. A `br_table` gets one small block per entry, to pass that entry's block arguments.
- An address `iadd(x, iconst guest_base)` becomes `x` with `offset=guest_base`.
- Nesting (Ramsey, "Beyond Relooper"): a block's merge children wrap it, the later in `order` outermost; a header is wrapped in `loop`; a jump backwards is `br` to the loop, to a merge block `br` to its block, else the target is written in place. A function that is not reducible is a `loop` around a `br_table` over all its blocks.

- [ ] **Step 1:** Write the harness `tests/common/translated.rs`: it instantiates a module in wasmi (tail calls on) whose linear memory is the guest's own memory (tests use `guest_base: 0`; wasmi clears the memory it is given, so instantiate before the code is copied in), with a table, the two words, and the helpers calling the native `rt` functions with host pointers. With the `translate` feature, `Guest::call` runs the machine code, restores the mapped regions, runs the module, and asserts the registers, flags, x87 state and the regions are the same. So every existing test compares both.
- [ ] **Step 2:** Write `tests/fuzz.rs`: 600 snippets of 10 random instructions (ALU, shifts, rotates, multiply, guarded divide, bit tests, conditional set/move/jump, stack, short loops, x87), 25 random inputs each through `Guest::call`; inputs include `0x7f800001`, `0xffc00000` and `0x7fc00000`. Seed from `FUZZ_SEED`.
- [ ] **Step 3:** Write `tests/translated.rs`:
  ```rust
  #[test]
  fn a_division_by_zero_reaches_the_games_handler() // `xor edx,edx; xor ecx,ecx; div ecx; ret` with a handler that records the event: both sides record Event::Trap(_, 0), neither traps in wasm
  #[test]
  fn the_guest_base_is_applied()                     // guest_base 0x2_0000 with the module's own memory: a store lands at base + address
  #[test]
  fn a_loop_gives_up_its_turn()                      // the word set to 1000 and refilled by rt_yield, a loop of 10_000 turns: 10 calls
  #[test]
  fn a_hooked_function_reaches_the_host()            // hooks [address]: rt_hook gets index 0, and the original's slot still runs it
  #[test]
  fn too_many_locals_is_an_error_that_names_the_function() {
      let e = translate_snippets(&[("big", big as Snippet)], &Options { max_locals: 10, ..Default::default() });
      assert!(matches!(e, Err(Error::TooManyLocals { addr: 0x401000, locals }) if locals > 10));
  }
  ```
- [ ] **Step 4:** Run `cargo test --release --features translate`. Expected: FAIL to compile, `translate` not found.
- [ ] **Step 5:** Implement `emit.rs`, `module.rs`, `translate()`.
- [ ] **Step 6:** Run `cargo test --release --features translate` with `FUZZ_SEED` unset, then 7 and 99. Expected: all pass, the fuzz comparing 15,000 calls each.
- [ ] **Step 7:** Commit: `git add -A src tests && git commit -m "Translate: the lifted code as a WebAssembly module, compared with the machine code"`

### Task 6: The command and the whole game

**Files:**
- Create: `src/bin/translate.rs`, `tests/translate_cli.rs`, `tests/game.rs`, `wasm/tools/check-module.mjs`
- Modify: `Cargo.toml` (`[[bin]] name = "translate"`, `required-features = ["translate"]`), `.gitignore` (`wasm/build/`)

**Interfaces:**
- Consumes: `translate()`, `platform::HOOKS`.
- Produces: `translate <FCopLAPD.exe> <out dir>` writes `game.wasm`, `game.json` (`{"slots": {"<address>": slot}, "foreign": slot, "hooked": [[address, slot]]}`) and `report.txt`; on any other EXE it exits 1 with `not the US FCopLAPD.exe` and writes nothing.

- [ ] **Step 1:** Write `tests/translate_cli.rs`:
  ```rust
  #[test]
  fn another_file_is_refused_and_nothing_is_written() {
      let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli");
      std::fs::create_dir_all(&dir).unwrap();
      std::fs::write(dir.join("other.exe"), b"MZ not the game").unwrap();
      let out = Command::new(env!("CARGO_BIN_EXE_translate")).arg(dir.join("other.exe")).arg(dir.join("out")).output().unwrap();
      assert!(!out.status.success());
      assert!(String::from_utf8_lossy(&out.stderr).contains("not the US FCopLAPD.exe"));
      assert!(!dir.join("out/game.wasm").exists());
  }
  ```
- [ ] **Step 2:** Run `cargo test --release --features translate --test translate_cli`. Expected: FAIL, no binary `translate`.
- [ ] **Step 3:** Implement `src/bin/translate.rs` (checksum with `ver::of_exe` before `Image::load`).
- [ ] **Step 4:** Run the test again. Expected: 1 passed.
- [ ] **Step 5:** Write `tests/game.rs`, `#[ignore]`, reading `FCOP_EXE`: translate the whole game with `guest_base: 0`; run every function 12 times from random registers, arguments and memory, as machine code and translated. A run that leaves the recompiled code, leaves memory, runs out of fuel or traps is not compared. An event handler stops the machine code's run if it leaves the recompiled code. Both runs start from the same memory; a difference is checked again with all of memory reset before each run (a stray write otherwise shows as a difference). Assert: no function differs, at least 1,300 functions compared, no unsupported instruction.
- [ ] **Step 6:** Run, with your own EXE: `$env:FCOP_EXE='<path>\FCopLAPD.exe'; cargo test --release --features translate --test game -- --ignored --nocapture`. Expected: PASS; note the report's tangled count (between 14 and 86), module size and most locals.
- [ ] **Step 7:** Write `wasm/tools/check-module.mjs <dir>`: compiles `game.wasm` synchronously (`new WebAssembly.Module`) and instantiates it with a stand-in memory, table and imports; prints size, compile time and `ok`.
- [ ] **Step 8:** Run `cargo run --release --features translate --bin translate -- <path>\FCopLAPD.exe wasm/build/game` then `node --no-wasm-lazy-compilation wasm/tools/check-module.mjs wasm/build/game`. Expected: `ok`, about 12 to 17 MB.
- [ ] **Step 9:** Commit: `git add Cargo.toml .gitignore src/bin/translate.rs tests/translate_cli.rs tests/game.rs wasm/tools/check-module.mjs && git commit -m "translate: the command, and the whole game compared"`

### Task 7: How deep the game calls, and how much memory it takes

**Files:**
- Modify: `src/rt.rs`, `src/lift.rs` (at call sites, `Host` mode), `src/platform/mod.rs` (heap high-water mark), `src/platform/kernel32.rs` (`terminate` prints), `src/jit.rs` (no code cache while measuring, as for `FCOP_COUNT`)
- Create: `tests/measure.rs`

**Interfaces:**
- Produces: `rt::set_measuring(bool)` (also `FCOP_MEASURE=1`), `rt::deepest() -> (u32, Vec<u32>)` (nesting depth of guest calls and the callers' addresses at the deepest point), and at exit the line `measure: depth <n> [<addresses>], heap top <hex>`.

- [ ] **Step 1:** Write `tests/measure.rs`: a snippet `recurse(n)` that pushes `n-1` and calls itself until 0.
  ```rust
  #[test]
  fn nesting_of_guest_calls_is_counted() {
      rt::set_measuring(true);
      let g = Guest::new(&[("recurse", recurse as Snippet)]);
      g.call(0, &[5]);
      assert_eq!(rt::deepest().0, 5);
  }
  ```
- [ ] **Step 2:** Run `cargo test --release --test measure`. Expected: FAIL to compile, `set_measuring` not found.
- [ ] **Step 3:** Implement. Counters are per guest thread; the reported depth is the largest of any.
- [ ] **Step 4:** Run `cargo test --release`. Expected: all pass.
- [ ] **Step 5:** Commit: `git add src tests/measure.rs && git commit -m "FCOP_MEASURE: the depth of guest calls and the heap's top"`
- [ ] **Step 6 (the user):** Build, copy (do not move) the CD folder into `game_files` next to the program, start with `$env:FCOP_MEASURE='1'`, play the busiest missions for a few minutes each, quit, and keep the `measure:` line each run prints (console or `fcop.log`).

### Task 8: How deep the browser's engine can go, and what follows

**Files:**
- Create: `tests/depth.rs` (`#[ignore]`), `wasm/tools/depth.mjs`
- Modify: `wasm/docs/superpowers/specs/2026-12-25-browser-port-design.md` (risks 1 and 4)

**Interfaces:**
- Consumes: `translate()`, Task 7's lines.
- Produces: in the design, the deepest nesting V8 allows for small, medium and large frames, on the page's stack and on a paused (JSPI) stack, the game's measured depth and heap top, the decision whether the writer must reuse locals, and the size of the guest region.

- [ ] **Step 1:** Write `tests/depth.rs`: translates `recurse` with 0, 200 and 2,000 pairs of `add eax,ebx; xor eax,ecx` before the recursive call (more locals, so larger frames in the engine's first compiler), and writes `depth-<pairs>.wasm` and its locals count to `CARGO_TARGET_TMPDIR`.
- [ ] **Step 2:** Write `wasm/tools/depth.mjs <dir>`: for each module finds by bisection the largest `n` that returns without `RangeError`, directly and through `WebAssembly.promising`.
- [ ] **Step 3:** Run `cargo test --release --features translate --test depth -- --ignored` and `node --experimental-wasm-jspi wasm/tools/depth.mjs target/tmp`. Expected: a table of three rows, two depths each.
- [ ] **Step 4:** Compare with the game's depth, weighting each function in the deepest chain by its locals. Write the result and the decision into the design. If the game does not fit with room to spare (twice), reusing locals in `emit.rs` is the first task of plan 2.
- [ ] **Step 5:** Commit: `git add tests/depth.rs wasm/tools/depth.mjs wasm/docs/superpowers/specs && git commit -m "Translate: how deep V8 can nest the game's calls"`
