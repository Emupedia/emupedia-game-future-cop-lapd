# Future Cop in the browser – design

Approved by the user on 2026-12-25.

## Intent

Play Future Cop: L.A.P.D. in a web page, as the other Emupedia game ports are played: open the
page and play. The game's program is built into the site's WebAssembly; the player supplies no
EXE and installs nothing. Only the game's data files are provided beside it.

## Goals

- The single-player game (Crime War, Precinct Assault, split screen) with the Glide renderer,
  sound, videos, keyboard, mouse and gamepad.
- First, the picture the native game gives out of the box: the original 37.5 frames a second,
  widescreen, the depth buffer, anti-aliasing and texture filtering.
- Game data is downloaded when the game first needs it and kept in the browser, with the
  settings and the saves.
- The same frame around the game as the other ports: the Emupedia Shell (EmuShell) bar.
- A published static site that needs no special server headers.
- Desktop Chrome and Edge 137+, supported and tested. Firefox 153+ and Safari 27+ have what is
  needed; they are tried where a machine is at hand and are not a release condition.

## Non-goals (first version)

- Network play (a tab has no TCP or UDP sockets).
- The software renderer and the Direct3D path.
- Phones and touch controls (the Android port's touch code can be reused later).
- The developer tools: savestates, recording, texture export, the launcher, the alternative menu.
- Remastered textures from a folder.
- The optional graphics effects and higher frame rates, which are off by default natively: a
  later step.
- The German and French versions (the site is built from one EXE, the US one).
- Older browsers.

## Anti-goals

- Any change in what the native builds do.
- A port that only works with cross-origin isolation headers.
- A player who has to find or pick the game's EXE.

## Constraints

- **The published build contains the game's program** (decided by the user, 2026-12-25): the
  translated code and, because the game reads its tables, texts and dialogs out of its EXE, the
  EXE's bytes. This publishes the original program, and it departs from the project's rule that
  nothing derived from the EXE is shared or committed: the built site is committed in `docs/`
  (decided by the user, 2026-12-25). The native builds and their releases keep the rule.
- The translation runs when the site is built, on a machine that has the EXE. CI without it can
  test the code but cannot build the site.
- The project is developed elsewhere: changes to existing files stay small and behind
  `cfg(target_arch = "wasm32")` (or a feature), so that upstream changes keep merging.

## What was measured

A throwaway test on the US EXE (native translator, V8 through Node 24):

- All 2,176 functions (174,098 instructions) translate to WebAssembly; none unsupported.
- The x86 tests, random instruction sequences, and about 12,000 runs from random register
  values over 1,395 of the game's functions gave the same registers, flags and memory as the
  machine code. The other functions need real game data or call imports; they are untested.
- With the two changes below (Cranelift's optimize pass, no search after a jump table) the
  module is 12 MB (23.6 MB without), the largest function has 12,096 locals (V8's limit is
  50,000) and 14 functions keep tangled control flow. The design keeps the search where a table
  is not proven complete, so the real numbers will lie between the two.
- V8 compiles a function when it is first called. Forced to compile all of them: 3.3 s and
  about 1.1 GB.
- Small hot loops run 1.1 to 1.3 times slower than machine code (up to 1.8 times on a busy
  computer). The first call of a long loop is 3 to 15 times slower (V8 does not swap code in a
  running function).
- The same loops through Cranelift's bytecode interpreter (Pulley): 90 to 135 times slower than
  machine code with the interpreter in WebAssembly, 95 to 160 times natively. Its tail-call
  loop, about 50 times natively, overflows the stack in WebAssembly.
- Translating took about 6 s natively.

Not measured: anything inside a browser, a real mission's frame rate, Firefox and Safari.

## Approaches considered

**How the x86 code runs**

| | | |
|---|---|---|
| **Translate when the site is built (chosen)** | The player needs no EXE and waits for no translation; the translator stays a native tool | The site publishes the game's program |
| Translate in the player's browser | Nothing of the game's is published | The player has to supply the EXE, and Cranelift has to run in the page |
| Cranelift's bytecode (Pulley) with its interpreter | Almost no new code | 90 to 135 times slower than machine code (measured in WebAssembly) |
| A new x86-to-WebAssembly translator | No Cranelift anywhere | Writes the meaning of every instruction a second time; two translators to keep alike |

The writer from Cranelift IR was chosen after the Pulley measurement, translation at build time
on 2026-12-25.

**The Windows and DirectX layer**

| | | |
|---|---|---|
| **Compile the existing Rust layer to wasm32 (proposed)** | 29,000 lines that already work; the Android port shows they move to another system | Its threads, files, clock and window have to be replaced |
| Rewrite it in JavaScript | Natural browser APIs | The same work again, and fixes upstream never arrive |

**Running the game's threads**

| | | |
|---|---|---|
| **One browser thread; each guest thread is a paused WebAssembly stack, using JSPI (proposed)** | No special headers; the game's threads already take turns | Needs recent browsers; Rust's in-memory stack must be switched by hand |
| Web Workers with shared memory | Real threads | Needs special server headers and a nightly Rust build |
| Asyncify (as Tyrian's fallback) | Older browsers too | The translated code would need the same treatment, and grows and slows |

## Design

### What the player sees

```
+------------------------------------------------------------+
| [EmuShell bar:  Sound  Video  Controls  Game  Saved data ] |
+------------------------------------------------------------+
|                                                            |
|                  Future Cop: L.A.P.D.                      |
|                 Loading...  ######-------                  |
|                                                            |
+------------------------------------------------------------+
```

Then the intro and the menu in the game's canvas. A first visit to a mission downloads it;
later visits do not. An unsupported browser gets a plain message that says why.

### At build time

1. **The translator**, a native tool: `discover`, `smc`, `lift` and the new writer. From the
   EXE it makes the game code as a WebAssembly module and a list saying which function-table
   slot each guest address has.
2. **The runtime**: `rt` and `platform/` compiled to wasm32.
3. **One `fcop.wasm`**: the game code and the EXE's bytes are merged into the runtime
   (binaryen's `wasm-merge`; if that fails, two files loaded side by side).

The game code imports the runtime's memory, its function table and its helper functions
(`rt_lookup`, `rt_x87`, ...). On wasm32 a Rust function pointer is a table slot, so
`rt::Dispatch` keeps its shape: the runtime calls guest functions through the shared table.

The translator runs natively but writes code for wasm32, so `Cpu` must have the same layout on
both sides; today its `mem` pointer differs in size (`rt.rs`).

### In the page

JavaScript: EmuShell, downloading and keeping the game data, starting the module, the browser
side of pausing and resuming.

### Memory

One linear memory. Guest address 0 sits at a small fixed offset (so that Rust never holds a
null pointer); the translated code applies it as the load and store instructions' own offset,
which costs nothing. The runtime's data, stacks and heap lie above the guest's region (linker
option). The guest image is placed from the built-in EXE bytes (`Image` reads bytes, not a
path).

The guest's heap arena ends at 1 GB today (`ARENA_HI`). It gets as large as the game needs,
which is measured first. Thunk addresses (`0x7f000000`) are expected never to be read as
memory and stay plain numbers; to be confirmed.

### Translator

- **The writer** (new): Cranelift IR to a WebAssembly module. One function per guest function,
  tail calls stay tail calls, control flow rebuilt as nested blocks and loops; a function
  whose flow cannot be nested runs a loop that switches between its blocks (4 to 23 times
  slower).
- **Cranelift's optimize pass** before writing (halves the module).
- **32-bit addresses**: today the lifter adds a 64-bit memory base (`Lifter::host`).
- **Jump tables**: today an address missing from a table searches every instruction of the
  function, which tangles any function that has a table and a loop. `discover` sizes tables by
  looking at their entries, so completeness is not proven. The search is left out only where
  the code's own range check before the jump (`cmp`/`ja`, a mask) covers no more entries than
  the table has, and stays everywhere else.
- **Spinning loops**: the native build lets another OS thread raise a flag that loops check. In
  a tab nothing else runs while a loop spins, so loop heads also count down and give up their
  turn every so often.
- Self-modifying code and the hooked functions work as today (the stubs go into the module).

### Threads and the browser's loop

- A small scheduler replaces the turn lock. A guest thread is a call into WebAssembly that JSPI
  can pause; only one runs at a time. It changes turn at imports and at loop heads.
- Each guest thread has its own region for Rust's in-memory stack, and the stack pointer is
  switched with it.
- Per-thread state now in `thread_local!` moves into the thread's record. No lock is held
  across a change of turn, and every wait becomes a scheduler wait.
- Showing a frame (`grBufferSwap`, the menu's message pump) waits for the browser's next frame;
  `Sleep` waits for its time. A hidden tab holds the game's clocks, as the Android port does in
  the background.

### The platform layer

| Today | In the browser |
|---|---|
| winit and glutin window and input | canvas and page events (winit's pumped loop does not exist on the web) |
| OpenGL 3.3 / GLES 3.2 (`glide.rs`, `gl.rs`) | WebGL2 through glow, shaders in GLSL ES as on Android |
| cpal audio | cpal's Web Audio backend, started by the first click |
| gilrs gamepads | gilrs' web backend |
| `std::fs` | a small file layer: a data file is downloaded when the game first opens it (the read pauses the guest thread) and kept in browser storage; settings and saves kept and written back |
| `std::time::Instant` | the browser's clock |
| `setup.rs` (finds, moves and removes files), `iso.rs` | not used: the data is served already sorted |
| `splash.rs` | the page's progress line |
| DirectShow videos (`src/mpeg`) | the same decoder, on a guest thread |
| `compiled.bin` | not needed: nothing is translated in the browser |

The game data is about 360 MB (missions 189 MB, videos 165 MB), no file over 21 MB, so it is
fetched file by file from an address given to the build.

Known WebGL2 gaps:

- **The depth attachment.** It is made whenever anything wants depth (`ao::depth_wanted`),
  which includes the depth buffer, on by default. It blends and masks each colour buffer on its
  own, and glow's web backend panics on those calls. First version: the depth buffer uses only
  its depth renderbuffer, and the attachment is not made while no effect is on.
- **The effects** (done 2026-12-26). They need the attachment. Instead of the per-buffer calls
  (`OES_draw_buffers_indexed`, which glow does not make), the browser gives it a framebuffer of
  its own without multisampling and draws each batch a second time into it, blended and masked
  as buffer 1 is elsewhere, its depth packed into RGBA8 as on Android. The picture keeps its
  anti-aliasing and no extension is needed. Only while an effect is on. In a headless browser
  all of them on hold 60 fps at 1280x960 and about 40 fps at 2560x1440, ambient occlusion and
  screen-space shadows costing most.
- The HDR target needs `EXT_color_buffer_float` and is left out without it, as refused features
  are today. Buffer fences are not needed.

### Where it lives

In this repository on a `wasm-port` branch, laid out like the other ports: `wasm/` (build
script, page, tools, EmuShell as a submodule in `wasm/shell`) and the built site in `docs/`,
published with GitHub Pages. `docs/` holds only the built site, as in the other ports: the
design and the plans are in `wasm/docs/`, the screenshots in `assets/screenshots/`. The
build script takes the path of the EXE. `wasm/README.md` carries the AI notice the other ports
carry.

## Testing

- The native tests keep passing unchanged.
- Translator, in `cargo test`: the x86 tests and random instruction sequences run through the
  written module and compared with the machine code. No game files needed.
- At each site build: the whole-game comparison with the EXE.
- Page: checks in a headless, muted Chromium on the built site: menu, mission, sound and saves.
- Real play, from step 3 on (below).

### Comparing real play

The comparisons above start from made-up values and reach about two thirds of the game's
functions. The rest are checked by playing: the native build and the web build get the same
recorded input, and the game's memory (its data and heap) is compared once per game frame, at
the frame wait where savestates are taken (`0x406a30`). The first frame that differs shows where
to look; the cause may be the writer or the new platform code.

It needs, as a test-only feature of both builds (releases unchanged):

- input applied at a game frame (today `FCOP_RECORD` notes milliseconds);
- a clock that advances by frames instead of the computer's;
- guest threads taking turns in the same order, which today depends on the host's timing;
- the same math library for sine, cosine and the like (`rt_x87` uses the host's);
- leaving out what only the host decides (sound buffers, unused stack).

If whole memory cannot be made to match, compare the state of the player and the enemies.

## Order of work

Each step ends with something that can be seen.

1. Measure how much memory the game uses (native build). The build tool translates the EXE and
   the result is merged with a wasm32 stub; the comparisons pass. Measure how deep guest calls
   can nest in the translated module before the engine's stack overflows, against how deep the
   game goes.
2. The runtime compiles for wasm32 and reaches the main menu in Chrome: scheduler, files,
   2D frames.
3. A mission with Glide on WebGL2, keyboard and mouse. **Decision point:** a mission holds the
   original 37.5 game frames a second with time to spare (the native build draws the first
   mission several hundred times a second). If it does not, stop and reconsider.
4. Sound, videos, gamepad, saves. The comparison of real play.
5. EmuShell bar, the published site, the README.
6. The optional effects and higher frame rates.

## Risks, the largest first

1. Pausing guest threads together with Rust's in-memory stack and the platform's locks: the
   least explored part; step 2 settles it.
2. **Functions that cannot nest.** With the jump-table proof of step 1, 38 functions still run
   as a loop over their blocks (slower, and costly to compile: forced to compile everything, V8
   takes 38 s, against 3 s with 14 such functions). A browser compiles a function when it is
   first called, so such a call may stall. Prove more forms of range check early in step 2.
3. The renderer on WebGL2.
4. The size of the guest's memory arena: from a measured play (`FCOP_MEASURE=1`).
5. Speed in a real mission: only small loops are measured.
6. Merging the game code into the runtime is untested.
7. **The engine's call stack**, measured in step 1 and small for now. In V8's first compiler a
   frame takes about 4 bytes per local; the page's stack and a paused one are both about 1 MB
   (1,700 nested calls of a 128-local function, 59 of a 4,124-local one; the optimising
   compiler allows about 33,000). The game's functions have a median of 217 locals, at most
   23,486; its heaviest chain of direct calls would take 178 KB. Calls through pointers are not
   counted, so a measured play confirms it. No reuse of locals for now.

## Decisions for the user

1. **Game data:** served with the site, so the player just opens the page (assumed from "I will
   provide only the game assets"), or each player picks the game's data folder, so that only the
   program is published.
2. **Browsers:** Chrome and Edge supported, Firefox and Safari tried where possible
   (proposed). Making all three a release condition needs machines to test them on; browsers
   older than those listed would need a second way of pausing.

## Left to the builder

File layout of the new Rust and JavaScript, the scheduler's interface, the size of the guest
region, how the multisampled depth is handled, which game settings get rows in the EmuShell bar
(same names and order as the other ports), and whether the build merges the two modules or
loads them side by side.
