// Export, Import and the saved games' names, the plain logic (made-up data):
//   node wasm/test/saved-data.mjs
import assert from 'node:assert/strict';
import { createSavedData, saveNames } from '../web/saved-data.js';

const bytes = (t) => new TextEncoder().encode(t);
/** A save.cfg with these names in its slots. */
const cfg = (names) => {
	const out = new Uint8Array(0x8d8);
	names.forEach((n, k) => out.set(bytes(n), 0x28 + k * 0x70));
	return out;
};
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

// a native game folder's files at any depth; an enormous one is not taken
const got = await data.read([
	{ name: 'save.cfg', path: 'copy/FCopLAPD/save.cfg', bytes: cfg(['gamma']) },
	{ name: 'controls.txt', path: 'controls.txt', bytes: new Uint8Array(2 * 1048576) },
]);
assert.deepEqual([...got.parts.keys()], ['FCopLAPD/save.cfg']);
assert.deepEqual(got.unusable, ['controls.txt']);
assert(got.lines.some((line) => line.includes('1 saved game')), got.lines.join('; '));
await data.apply(got.parts);
// (the running game writes nothing back over it from here on)
assert.deepEqual(calls, ['freeze', 'put FCopLAPD/save.cfg']);
console.log('saved-data: ok');
