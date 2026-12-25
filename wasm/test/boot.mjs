// The built runtime loads, calls the translated game and pauses:
//   node --experimental-wasm-jspi wasm/test/boot.mjs     (after: node wasm/build.mjs --test)
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const site = new URL('../build/site/', import.meta.url);
const glue = await import(new URL('fcop.js', site));
const ex = await glue.default({ module_or_path: await readFile(new URL('fcop_bg.wasm', site)) });

assert.equal(ex.__stack_pointer.value, 0x800000, 'the main stack');
assert.equal(glue.smoke(), 2, "the game's own strchr");
assert.equal(await WebAssembly.promising(ex.pause_probe)(), 7, 'a pause and back');
console.log('boot: ok');
