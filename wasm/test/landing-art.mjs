// Reading the pictures of the menu's art file for the landing page (made-up data, no game files).
//   node wasm/test/landing-art.mjs
import assert from 'node:assert/strict';
import { bitmaps } from '../web/landing-art.js';

/** A BMP file of `size` bytes: its magic and its size, the rest zeros. */
const file = (size) => {
	const b = Buffer.alloc(size);
	b.write('BM');
	b.writeUInt32LE(size, 2);
	return b;
};
const count = (n) => {
	const b = Buffer.alloc(4);
	b.writeUInt32LE(n);
	return b;
};
const data = Buffer.concat([count(2), file(58), file(70)]);
assert.deepEqual(bitmaps(new Uint8Array(data)).map((b) => b.length), [58, 70], 'one after another, after their count');
assert.deepEqual(bitmaps(new Uint8Array(data.subarray(0, 40))), [], 'cut short: none');
assert.deepEqual(bitmaps(new Uint8Array(Buffer.concat([count(1), Buffer.from('not a picture at all')]))), [], 'not a BMP: none');
assert.deepEqual(bitmaps(new Uint8Array(0)), []);
console.log('landing-art: ok');
