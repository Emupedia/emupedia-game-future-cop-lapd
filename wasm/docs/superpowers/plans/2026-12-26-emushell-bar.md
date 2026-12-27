# EmuShell Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The browser version gets the Emupedia Shell game bar and settings panel around the game, with the game's volumes, frame rate, keys and saved data in it, as the other ports have.

**Architecture:** The page calls EmuShell's `createCanvasShell` around the game's canvas (stage 1, tasks 1 to 4: page JavaScript and a few browser-only game changes). The bar reads the running game's settings straight from the runtime and queues changes, which the game's own thread applies at its next message pump with the game's own functions (stage 2, tasks 5 to 7).

**Tech Stack:** EmuShell (plain ES modules), the existing wasm runtime (Rust, wasm-bindgen 0.2.129), headless Chrome over the DevTools protocol for the checks, Node 24.

**Spec:** `wasm/docs/superpowers/specs/2026-12-26-emushell-bar-design.md`

## Global Constraints

- The native builds do not change: after every task `cargo test --release` and `cargo test --release --features translate` pass. Changes to existing Rust files are behind `cfg(target_arch = "wasm32")` (or a feature).
- EmuShell is the submodule `wasm/shell`, URL `https://github.com/Emupedia/emupedia-shell.git`, at commit `1df9db8` (its latest, which the other ports use). It is not changed. The page uses `createCanvasShell` without `sdl`; the shell's id is `fcop`.
- Bar and panel, names as given: Game (Saved Data); Video (Frame rate, Aspect ratio, Scale, Scaler, Effects, Brightness); Sound (master, Music, Sound FX, Movies); Controls (Redefine keyboard keys, Redefine mouse buttons); User Interface; How to play; About.
- Frame rates: Original (37.5), 60, 75, 100, 120, 144, 165, 240, 300, Display rate. No Unlimited. Volumes: 0 to 100 in the bar, 0 to 127 in the game.
- Browser checks are headless and muted, open no window on the desktop, remove their profiles and temporary files, and stop only processes they started. Input goes through the page only.
- Nothing made from the EXE is committed. No local paths, machine details or names of data repositories in committed files.
- Build: `node wasm/build.mjs --test` with `FCOP_EXE` and `BINARYEN`, at low priority with 4 jobs. Browser checks: `FCOP_DATA=<game folder>`.

## Review Focus

1. A setting changed in the bar while the game's own dialog for it is open: it is kept, and keyboard keys are never written into the gamepad's table (Task 5).
2. A browser that refuses storage: the game goes on and Export says what is missing, without a page error (Task 3).
3. Files imported from a native game folder that name the software renderer or a resolution: the game starts with the 3D renderer at the window's size (Task 4).
4. Scale below 1x: the picture follows window changes and the mouse still hits the menu (Task 2).
5. A key the game's defaults give to two actions, or a key taken from player 2: the bar shows it once and rebinding works (Tasks 5 and 7).

## File Structure

| File | Holds |
|---|---|
| `wasm/shell/` | the EmuShell submodule |
| `wasm/web/shell-config.js` | what the page tells the shell: options, texts, rows |
| `wasm/web/sizer.js` | the canvas's backing size: the window's, or the one the Scale asks for |
| `wasm/web/saved-data.js` | Export, Import, Forget over the kept files (plain logic) |
| `wasm/web/game-keys.js` | the shell's keys provider over the game's bindings (plain logic) |
| `src/platform/shell.rs` | settings of the running game: read, queue, apply on the game's thread |
| `wasm/test/shell.mjs` | the bar in a browser |
| `wasm/test/saved-data.mjs`, `wasm/test/game-keys.mjs` | the plain logic, under Node |

---

### Task 1: The shell's stage around the game

**Files:**
- Create: `.gitmodules` (submodule `wasm/shell`), `wasm/web/shell-config.js`, `wasm/test/shell.mjs`
- Modify: `wasm/build.mjs`, `wasm/web/index.html`, `wasm/web/main.js`, `wasm/web/page.js`, `wasm/test/cdp.mjs`, `wasm/test/menu.mjs`

**Interfaces:**
- Produces: `shellOptions({ canvas, glue }) -> object` for `createCanvasShell` (later tasks add fields to its argument and to the result); `window.fcop.shell` in test builds.

- [ ] **Step 1: Let the test driver find the canvas anywhere in the page.** In `cdp.mjs`, `onPage(x, y)` takes the box from `document.getElementById("game").getBoundingClientRect()` (its left and top added). Run `menu.mjs` on the current build. Expected: `menu: ok`.
- [ ] **Step 2: Write the failing check** `wasm/test/shell.mjs`, with the server, `visit` and `kept` helpers as in `saves.mjs`:

```js
const openPanel = (p) => p.evaluate(`document.getElementById('b-settings').click()`);
const row = (p, text) => p.evaluate(`(() => {
	const r = [...document.querySelectorAll('#bar-panel .prow')].find((b) => b.textContent.includes(${JSON.stringify(text)}));
	r?.click();
	return !!r;
})()`);
const p = await visit();
assert(await p.evaluate(`!!document.querySelector('#stage:not([hidden]) #bar')`), 'the game bar is there');
assert(await p.evaluate(`!!document.querySelector('.frame > canvas#game')`), 'the game is in the frame');
await openPanel(p);
assert(await row(p, 'About'), 'About is listed');
await openPanel(p); // closes it
await p.click(158, 244); // PREFERENCES, in the game's picture
await p.until('fcop.dialog()', 10_000);
```
  The file ends, after every later task's part too, with `assert.deepEqual(errors of every page, [])`. And in `menu.mjs`, part "the movies": `assert(await page.evaluate("!!document.querySelector('.frame > video#movie')"), 'the movie plays inside the frame')`; part "Quit": the end message is `#overlay:not([hidden]) #overlay-title` with text `Game ended` (instead of the status line).
- [ ] **Step 3: Run** `shell.mjs`. Expected: FAIL, "the game bar is there".
- [ ] **Step 4: Implement.** `git submodule add https://github.com/Emupedia/emupedia-shell.git wasm/shell`, checked out at `1df9db8`. `build.mjs` copies `wasm/shell/web` to `site/shell` and fails with "run git submodule update --init wasm/shell" when it is not there. `index.html`: link `shell/style.css` before the page's own styles, a `<main>`, the canvas as now; `#movie` is `position:absolute; inset:0`. `main.js`: `createCanvasShell(shellOptions({ canvas, glue }))` once the runtime is loaded; `shell.show(); shell.start()` at the click; at the game's end `shell.stop(); shell.showEnd('Game ended', '')`. `page.js` `movie_play` appends the video to `.frame` (else the body). `shellOptions` gives `id: 'fcop'`, `canvas`, `stage: { label: 'Future Cop', about }`, `bar: { about: { label: 'About Future Cop', help } }`, `fullscreenKeys: ['Escape', 'KeyW', 'KeyT', 'KeyN']`. The About block is `<section class="about-block" data-about="game">` with the spec's three facts.
- [ ] **Step 5: Run** the build, then `shell.mjs`, `menu.mjs`, `saves.mjs`. Expected: `menu: ok`, `saves: ok`, shell passes.
- [ ] **Step 6: Commit** `browser: the Emupedia Shell around the game`.

---

### Task 2: Picture, sound and the bar's own settings

**Files:**
- Create: `wasm/web/sizer.js`
- Modify: `wasm/web/shell-config.js`, `wasm/web/main.js`, `wasm/web/page.js`, `wasm/runtime/src/lib.rs`, `wasm/runtime/src/checks.rs` (`frames` moves to `lib.rs`), `wasm/test/shell.mjs`

**Interfaces:**
- Produces: `createSizer(canvas, resize) -> { ask(width, height), refresh() }` (backing size = the asked CSS size, else the canvas's, times `devicePixelRatio`); `page.sound() -> { setVolume(0..1), setMuted(bool), unlock(), ctx }` and `page.level() -> number` (the gain in effect; `window.fcop.level`); `glue.frames()` in every build. `main.js` builds `window.fcop` when `glue.smoke` exists (no longer `glue.frames`).

- [ ] **Step 1: Write the failing checks** in `shell.mjs`:

```js
const set = (p, id, value, type = 'change') => p.evaluate(`(() => { const e = document.getElementById('${id}'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('${type}', { bubbles: true })); })()`);
await set(p, 'volume', '0', 'input');
assert.equal(await p.evaluate('fcop.level()'), 0, 'the bar silences the game');
await set(p, 'volume', '80', 'input');
assert(Math.abs(await p.evaluate('fcop.level()') - 0.8) < 0.01);
// Scale 0.5x: a smaller picture, the mouse still on the menu, also after the window changes
const half = await p.evaluate(`[...document.getElementById('picturesize').options].find((o) => o.textContent.startsWith('0.5x')).value`);
await set(p, 'picturesize', half);
const halved = `document.getElementById('game').width < document.getElementById('game').clientWidth * devicePixelRatio * 0.55`;
await p.until(halved, 5_000);
await p.resize(1000, 900);
await p.sleep(500);
assert(await p.evaluate(halved), 'still halved in another window');
await p.click(158, 244);
await p.until('fcop.dialog()', 10_000);
await p.key('Escape', 27);
// a screen effect shows a picture
await p.evaluate(`(() => { const s = document.getElementById('effect'); s.value = [...s.options].find((o) => o.value !== 'off').value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
await p.until(`!!document.querySelector('.frame > canvas.display')`, 10_000);
await p.sleep(2000);
assert((await p.screenshot()).length > 100_000, 'the effect draws the menu, not black');
```
- [ ] **Step 2: Run** `shell.mjs`. Expected: FAIL, `fcop.level is not a function`.
- [ ] **Step 3: Implement.** `page.js`: a `GainNode` between the sources and the destination; the movie's `volume` is the game's times the bar's level (0 when muted). `shell.sound.attach(page.sound())`, then apply `shell.sound.volume` and `muted` at once. The WebGL context gets `preserveDrawingBuffer: true`. `main.js` replaces its `size()` by the sizer. `shellOptions` adds `picture: { size: sizer.ask, density: () => devicePixelRatio, min: { width: 640, height: 480 }, renderer: 'WebGL 2' }`, `aspect: true`, `capture: false`, `frames: () => glue.frames()`; `main.js` calls `shell.picture.apply()` once the game has drawn its first picture.
- [ ] **Step 4: Run** the build, `shell.mjs`, `menu.mjs`. Expected: pass.
- [ ] **Step 5: Commit** `browser: the bar's volume, scale, aspect, effects and frame counter`.

---

### Task 3: Saved data

**Files:**
- Create: `wasm/web/saved-data.js`, `wasm/test/saved-data.mjs`
- Modify: `wasm/web/files.js`, `wasm/web/shell-config.js`, `wasm/test/files.mjs`, `wasm/test/shell.mjs`, `wasm/test/saves.mjs` and `wasm/test/game.mjs` (the `save` helper moves there)

**Interfaces:**
- Produces, in `files.js`: `put(path, bytes)` (throws when storage refuses), `clear()` (every kept file), `freeze()` (`keep` and `forget` do nothing from then on).
- Produces, in `saved-data.js`: `saveNames(bytes) -> string[]` (20 slots, the name 24 bytes at `0x28 + k * 0x70`, without `""` and `-EMPTY-`); `createSavedData(files) -> ` the shell's `bar.data` (`available, files, importable, read, apply, accept`); files are named `FCopLAPD/<name>`; importable names are `save.cfg`, `autosave.cfg`, `registry.txt`, `controls.txt`, `gamepad.txt` in any case, at any depth, at most 1 MiB each.

- [ ] **Step 1: Write the failing test** `wasm/test/saved-data.mjs`:

```js
import assert from 'node:assert/strict';
import { createSavedData, saveNames } from '../web/saved-data.js';
const bytes = (t) => new TextEncoder().encode(t);
const cfg = (names) => { const out = new Uint8Array(0x8d8); names.forEach((n, k) => out.set(bytes(n), 0x28 + k * 0x70)); return out; };
assert.deepEqual(saveNames(cfg(['alpha', '-EMPTY-', 'beta'])), ['alpha', 'beta']);
const calls = [];
const files = {
	kept: () => [['FCopLAPD/save.cfg', cfg(['alpha'])], ['FCopLAPD/registry.txt', bytes('x')]],
	put: (path) => calls.push(`put ${path}`),
	freeze: () => calls.push('freeze'),
};
const data = createSavedData(files);
assert.deepEqual(data.files().map((f) => f.name).sort(), ['FCopLAPD/registry.txt', 'FCopLAPD/save.cfg']);
assert(data.importable('SAVE.CFG') && data.importable('gamepad.txt') && !data.importable('FCopLAPD.exe'));
const got = await data.read([
	{ name: 'save.cfg', path: 'copy/FCopLAPD/save.cfg', bytes: cfg(['gamma']) },
	{ name: 'controls.txt', path: 'controls.txt', bytes: new Uint8Array(2 * 1048576) },
]);
assert.deepEqual([...got.parts.keys()], ['FCopLAPD/save.cfg']);
assert.deepEqual(got.unusable, ['controls.txt']);
assert(got.lines.some((line) => line.includes('1 saved game')));
await data.apply(got.parts);
assert.deepEqual(calls, ['freeze', 'put FCopLAPD/save.cfg']);
console.log('saved-data: ok');
```
  In `files.mjs`, after its last visit: `files.freeze()`, run `selftest_files`, and `storage` is unchanged.
- [ ] **Step 2: Run** both. Expected: FAIL, no `saved-data.js`; `files.freeze is not a function`.
- [ ] **Step 3: Implement** them, and in `shellOptions`: `bar.data`; `forget: { confirm, clear }` (freeze, the kept files, the `fcop.` keys of `localStorage`, the database `fcop-wasm`; downloaded data stays); `bar.menu.game` as a `goRow('Saved Data', 'saved', 'N saved games' | 'no saved games', help)` and `bar.menu.views.saved` listing the names and ending with `ui.dataRows(d)`; `bar.texts.askLeave`.
- [ ] **Step 4: Write the failing browser check** in `shell.mjs`, in a page opened with `before` = a script that makes `confirm` answer true and, for a link with `download`, fetches its `href` into `window.__export` (an `Array` of bytes) instead of downloading:

```js
await save(p, 'alpha', () => p.click(300, 228));
await openPanel(p); await row(p, 'Saved Data');
assert(await p.evaluate(`document.getElementById('bar-panel').textContent.includes('alpha')`), 'the save is listed');
await row(p, 'Export data');
await p.until('window.__export', 10_000);
const zip = await p.evaluate('window.__export');
const reloaded = `document.getElementById('status').textContent === 'Click to play'`;
await openPanel(p); await row(p, 'Saved Data'); await row(p, 'Forget data');
await p.until(reloaded, 90_000);
assert.equal(await kept(p, 'save.cfg'), '', 'forgotten');
await begin(p); await skipMovies(p); await p.sleep(12_000);
await p.evaluate(`(() => {
	const input = document.getElementById('pick-import');
	const files = new DataTransfer();
	files.items.add(new File([new Uint8Array(${JSON.stringify(zip)})], 'save.zip'));
	input.files = files.files;
	input.dispatchEvent(new Event('change'));
})()`);
await p.until(reloaded, 90_000);
assert((await kept(p, 'save.cfg')).includes('alpha'), 'the import brought the save back');
```
  with a last page whose `before` script makes `Storage.prototype.setItem` throw: the menu comes up, a save is made, `page.errors` is empty.
- [ ] **Step 5: Run** the build, `saved-data.mjs`, `files.mjs`, `shell.mjs`, `saves.mjs`. Expected: all pass.
- [ ] **Step 6: Commit** `browser: export, import and forget saved data from the bar`.

---

### Task 4: The game's Preferences in the browser

**Files:**
- Modify: `src/platform/dialog/extend.rs`, `src/platform/fps.rs`, `src/platform/advapi32.rs`, `src/platform/display.rs`, `wasm/runtime/src/checks.rs`, `wasm/web/main.js`, `wasm/test/shell.mjs`

**Interfaces:**
- Produces: `fps::stored() -> Option<u32>`; `fps::keeps_display(stored: Option<u32>, chosen: u32, picked: u32) -> bool`; test exports `dialog_has(template: u32, id: u32) -> bool` and `render_size() -> Vec<u32>` as `fcop.has` and `fcop.render`.

- [ ] **Step 1: Write the failing test** in `fps.rs`:

```rust
#[test]
fn ok_keeps_the_display_rate_when_nothing_was_chosen_or_changed() {
    assert!(keeps_display(None, 60, 60));
    assert!(!keeps_display(None, 60, 120)); // the player picked another
    assert!(!keeps_display(Some(60), 60, 60)); // stored: saved again
}
```
  and in `shell.mjs`:

```js
await p.click(158, 244); await p.until('fcop.dialog()', 10_000);
for (const id of [0x7e01, 0x7e03, 0x7e04, 0x7e20]) assert(!(await p.evaluate(`fcop.has(101, ${id})`)), `control ${id.toString(16)} is hidden`);
assert(await p.evaluate('fcop.has(101, 0x7e21)'), 'Show FPS stays');
await p.click(160, 428); // "Ok"
await p.until('!fcop.dialog()', 10_000);
assert(!(await kept(p, 'registry.txt')).includes('FrameRate'), 'the rate still follows the screen');
// a registry as a native folder could bring: software renderer and 320x200
await p.evaluate(`(() => { const k = 'fcop-file:FCopLAPD/registry.txt';
	localStorage.setItem(k, btoa(atob(localStorage.getItem(k)).replace(/^Group = .*$/m, 'Group = sz:Software\\nRenderSize = dword:014000c8'))); })()`);
const q = await visit();
await q.click(484, 303); // START
await q.until('fcop.depth()', 60_000);
assert(await q.evaluate('fcop.depth()'), 'the 3D renderer');
assert.deepEqual(await q.evaluate('fcop.render()'), await q.evaluate(`[document.getElementById('game').width, document.getElementById('game').height]`));
```
- [ ] **Step 2: Run** `cargo test --release --lib keeps_display` and `shell.mjs`. Expected: FAIL (`keeps_display` unknown; `fcop.has is not a function`).
- [ ] **Step 3: Implement**, all behind `cfg(target_arch = "wasm32")`: `adjust` removes the renderer choice and its label, the Resolution list with the "Display Mode" label and window note, Fullscreen and V-Sync from Preferences; `ok` does not call `fps::set_chosen` when `keeps_display`; after the registry is read, `Group` is `3Dfx`; `display::render_size` is the window's size.
- [ ] **Step 4: Run** `cargo test --release`, the build, `shell.mjs`, `menu.mjs`. Expected: all pass. Look at a screenshot of Preferences: no overlapping rows.
- [ ] **Step 5: Commit** `browser: Preferences without what a page cannot do; the display rate stays`.

---

### Task 5: The running game's settings, for the page

**Files:**
- Create: `src/platform/shell.rs` (`#[cfg(any(target_arch = "wasm32", test))]`)
- Modify: `src/platform/{mod.rs, user32.rs, dialog/mod.rs, fps.rs, advapi32.rs}`, `wasm/runtime/src/lib.rs`, `wasm/web/main.js`, `wasm/test/shell.mjs`

**Interfaces:**
- Produces:

```rust
pub enum Change { Volume { which: u8, value: u8 }, FrameRate(Option<u32>), Bind { player: u8, action: u8, key: u8 }, ResetKeys }
pub struct State { pub volumes: [u8; 3], pub frame_rate: Option<u32>, pub keys: [[u8; 15]; 2] } // volumes: effects, music, movies; None: display rate; keys: virtual key, 0 none or joystick
pub fn bind(keys: &mut [[u8; 15]; 2], player: usize, action: usize, key: u8);   // the key leaves every other action
pub fn overlay(state: State, pending: &[Change]) -> State;                      // what is waiting, shown as done
pub fn due(change: &Change, dialog_open: impl Fn(u32) -> bool) -> bool;         // not while the game's own dialog for it is open
pub fn push(change: Change);
pub fn apply(c: &mut Cpu);                                                      // the game's thread
pub fn state() -> Option<String>;  // {"volumes":[..],"frameRate":null|n,"keys":[[..],[..]]}; None before the first apply
```
- Exports (every build): `shell_state() -> Option<String>`, `shell_volume(which: u8, value: u8)`, `shell_frame_rate(rate: Option<u32>)`, `shell_bind(player: u8, action: u8, key: u8)`, `shell_reset_keys()`, `shell_vk(code: &str) -> u8`. Test builds: `window.fcop.settings = { state, volume, frameRate, bind, reset, vk }`.
- Game facts: volumes are bytes at `Us(0x511e25..28)`, applied by `0x4329f0`, `0x432a20`, `0x432a70` (one argument each) and stored by `0x408e70(effects, music, movies)`; binding tables are `(device, key)` pairs at `Us(0x511c20) + 0x80 * player + 8 * action`, device 0 keyboard, action order forward, back, turn right, turn left, gun, action, special, jump, map, camera, jink left, jink right, heavy weapon, change target, Transform; `controls_save` is `0x417bc0`; reset is: profile choices at `Us(0x4a01b0)` and `+4` to 0, `controls.txt` removed, `controls_default` `0x417aa0`, then `controls_save`.

- [ ] **Step 1: Write the failing tests** in `shell.rs`:

```rust
#[test]
fn a_key_does_one_thing() {
    let mut keys = [[0u8; 15]; 2];
    bind(&mut keys, 0, 0, 38);
    bind(&mut keys, 1, 3, 38);
    assert_eq!((keys[0][0], keys[1][3]), (0, 38));
}
#[test]
fn the_state_shows_what_is_waiting() {
    let now = State { volumes: [10, 20, 30], frame_rate: Some(60), keys: [[0; 15]; 2] };
    let shown = overlay(now, &[Change::Volume { which: 1, value: 99 }, Change::FrameRate(None)]);
    assert_eq!(shown.volumes, [10, 99, 30]);
    assert_eq!(shown.frame_rate, None);
}
#[test]
fn a_change_waits_for_its_own_dialog() {
    let key = Change::Bind { player: 0, action: 0, key: 73 };
    assert!(!due(&key, |t| t == 113) && due(&key, |t| t == 152));
    assert!(!due(&Change::ResetKeys, |t| t == 113));
    assert!(!due(&Change::Volume { which: 0, value: 1 }, |t| t == 152));
    assert!(!due(&Change::FrameRate(None), |t| t == 101));
}
```
  and in `shell.mjs`:

```js
const keptHas = (name, text) => `atob(localStorage.getItem('fcop-file:FCopLAPD/${name}') ?? '').includes(${JSON.stringify(text)})`;
await p.until('fcop.settings.state()', 10_000);
await p.evaluate('fcop.settings.volume(1, 127)');
await p.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
await p.evaluate(`fcop.settings.bind(0, 0, fcop.settings.vk('KeyI'))`);
await p.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 73`, 5_000);
await p.until(keptHas('controls.txt', 'Keyboard'), 5_000);
await p.evaluate('fcop.settings.reset()');
await p.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 38`, 5_000);
```
- [ ] **Step 2: Run** `cargo test --release --lib shell::` and `shell.mjs`. Expected: compile error; `fcop.settings` undefined.
- [ ] **Step 3: Implement.** `apply` is called (wasm only) from `user32::pump_messages` after the game's pump and from the dialog loop. It holds back volume changes while dialog 152 is open, frame rate while 101 is open, and key changes and reset while 113 is open. A frame rate of `None` removes the stored value (`advapi32::remove_value`, new) and follows the screen again; a stored Unlimited reads as `None`. `state()` reads memory and the registry and lays the pending changes over them.
- [ ] **Step 4: Run** `cargo test --release`, the build, `shell.mjs`, `menu.mjs`, `saves.mjs`. Expected: all pass.
- [ ] **Step 5: Commit** `browser: the running game's volumes, frame rate and keys for the page`.

---

### Task 6: Volumes and frame rate in the panel

**Files:**
- Modify: `wasm/web/shell-config.js`, `wasm/web/main.js`, `wasm/test/shell.mjs`

**Interfaces:**
- Consumes: `glue.shell_state`, `shell_volume`, `shell_frame_rate`.
- Produces: `volumes` = Music (`vol-music`), Sound FX (`vol-sfx`), Movies (`vol-movies`) with `volumesWatch: 500`; `picture.frameRate = { choices, dflt: 'display', set }` with values `'0'`, `'60'` … `'300'`, `'display'` (marked `display: true`).

- [ ] **Step 1: Write the failing checks** in `shell.mjs`:

```js
await set(p, 'vol-music', '100', 'input');
await p.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
// the game's own Audio screen moves the bar's slider
await p.click(158, 244); await p.until('fcop.dialog()', 10_000);
await p.click(209, 208); await p.sleep(1000); // "Audio"
await p.click(265, 194);                      // the left end of Music Volume
await p.click(159, 379);                      // "Ok"
await p.until(`Number(document.getElementById('vol-music').value) < 10`, 5_000);
// Preferences' frame rate shows in the bar
await p.click(418, 323); await p.sleep(800); await p.click(418, 337); // "Original"
await p.click(160, 428);
await p.until(`document.getElementById('smooth').value === '0'`, 5_000);
// and the bar's choice is the game's
await set(p, 'smooth', '60');
await p.until(keptHas('registry.txt', 'FrameRate = dword:0000003c'), 5_000);
await set(p, 'smooth', '0');
await p.until(keptHas('registry.txt', 'FrameRate = dword:00000000'), 5_000);
await p.click(484, 303);
await p.until('fcop.depth()', 60_000);
await p.sleep(5000);
const count = () => p.evaluate('[fcop.frames(), performance.now()]');
const [first, at] = await count();
await p.sleep(4000);
const [later, then] = await count();
const rate = (later - first) / ((then - at) / 1000);
assert(rate > 34 && rate < 41, `the original rate (${rate.toFixed(1)} pictures a second)`);
// a new visit has both
const again = await visit();
assert.equal(await again.evaluate(`document.getElementById('smooth').value`), '0');
assert(await again.evaluate(`Number(document.getElementById('vol-music').value) < 10`));
```
- [ ] **Step 2: Run** `shell.mjs`. Expected: FAIL, no element `vol-music`.
- [ ] **Step 3: Implement.** Percent is `round(value * 100 / 127)` and back `round(percent * 127 / 100)`. The game's value is the truth: once `shell_state()` answers, the page writes `frameRate` into the shell's choice (`fcop.framerate`) before `shell.picture.apply()`, and every 500 ms after that, when they differ, sets the choice and the `#smooth` select and dispatches `refresh`.
- [ ] **Step 4: Run** the build, `shell.mjs`, `menu.mjs`. Expected: pass.
- [ ] **Step 5: Commit** `browser: the game's volumes and frame rate in the settings panel`.

---

### Task 7: Keys and How to play

**Files:**
- Create: `wasm/web/game-keys.js`, `wasm/test/game-keys.mjs`
- Modify: `wasm/web/shell-config.js`, `wasm/test/shell.mjs`, `wasm/README.md`, `PLAN.md`

**Interfaces:**
- Consumes: the `shell_*` exports.
- Produces: `createGameKeys({ state, bind, reset, vk }) -> ` the shell's keys provider: `slots: 1`, `live: true`, action ids `p1.forward` … `p2.transform` in the order of Task 5, groups Movement, Weapons, Other and "Player 2: …"; `available()` is false while `state()` is null; labels Move forward, Move back, Turn right, Turn left, Fire gun, Action, Special weapon, Jump, Map, Camera, Jink left, Jink right, Heavy weapon, Change target, Transform; a key is the virtual key as a string; mouse buttons `'1'` left, `'2'` right, `'4'` middle, `'5'` back, `'6'` forward.

- [ ] **Step 1: Write the failing test** `wasm/test/game-keys.mjs`:

```js
import assert from 'node:assert/strict';
import { checkKeysProvider } from '../shell/web/gamekeys.js';
import { createGameKeys } from '../web/game-keys.js';
const keys = [[38, 40, 39, 37, 32, 88, 17, 90, 77, 9, 65, 68, 18, 83, 67], new Array(15).fill(0)];
keys[1][4] = 32; // one key on both players' guns
const calls = [];
const provider = createGameKeys({
	state: () => ({ keys }),
	bind: (...a) => calls.push(a),
	reset: () => calls.push('reset'),
	vk: (code) => ({ KeyI: 73, ArrowUp: 38 })[code] ?? 0,
});
checkKeysProvider(provider);
assert.equal(provider.read()['38'], 'p1.forward');
assert.equal(provider.read()['32'], 'p1.gun', 'shown once');
assert.deepEqual(provider.mouse.buttons.map((b) => b.key), ['1', '2', '4', '5', '6']);
assert.deepEqual(provider.fromEvent({ code: 'KeyI' }), { key: '73' });
assert(provider.fromEvent({ code: 'IntlYen' }).refused);
provider.bind('73', 'p2.jump');
assert.deepEqual(calls.at(-1), [1, 7, 73]);
provider.bind('38', null);
assert.deepEqual(calls.at(-1), [0, 0, 0]);
assert.equal(provider.label('38'), 'Up arrow');
assert.equal(provider.code('38'), 'ArrowUp');
console.log('game-keys: ok');
```
  and in `shell.mjs`: open the panel, `row` "Controls", "Keyboard controls", "Redefine keyboard keys", "Move forward"; `p.key('KeyI', 73, 'i')`; the state's `keys[0][0]` becomes 73; in the mission, holding `KeyI` for 4 s raises `fcop.blends()` by more than 100 (the robot walks); on a new visit it is still 73; the "Reset" row puts 38 back. "How to play" opens and names the pause key.
- [ ] **Step 2: Run** `game-keys.mjs`. Expected: FAIL, no `game-keys.js`.
- [ ] **Step 3: Implement** it (labels and `code` come from a list of `KeyboardEvent.code`s run through `vk`), give `shellOptions` `keys` and `bar.menu.howTo.more` (Escape pauses, Space skips a movie, menus take the mouse).
- [ ] **Step 4: Run** `game-keys.mjs`, the build, `shell.mjs`. Expected: pass.
- [ ] **Step 5: Document.** `wasm/README.md`: the bar, `git submodule update --init wasm/shell`, the two new Node checks and `shell.mjs`, that the built site carries the GPL shell; `PLAN.md` section 4: the EmuShell bar done, gamepads and publishing open.
- [ ] **Step 6: Commit** `browser: redefine keys from the bar; How to play`.

## Final checks

- [ ] `cargo test --release` and `cargo test --release --features translate`. Expected: all pass, no warnings.
- [ ] Node, after `node wasm/build.mjs --test`: `boot.mjs`, `threads.mjs`, `files.mjs` (with `--experimental-wasm-jspi`), `movies.mjs`, `saved-data.mjs`, `game-keys.mjs`. Expected: each prints ok.
- [ ] Browser: `saves.mjs`, `shell.mjs`, `menu.mjs` with `FCOP_DATA`. Expected: each prints ok.
- [ ] The user tries the bar in the app's browser pane.
