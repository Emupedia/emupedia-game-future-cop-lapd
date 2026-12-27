// Cutting the landing page's pieces out of the menu's art file (made-up data, no game files), and
// the style sheet committed with them.
//   node wasm/test/landing-art.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';
import { bitmaps, bmp, png, sheet } from '../tools/landing-art.mjs';

/** A 16-bit BMP of w x h pixels, its colour at (x, y) `at(x, y)` (5 bits a colour). */
function file(w, h, at) {
	const row = (w * 2 + 3) & ~3;
	const b = Buffer.alloc(54 + row * h);
	b.write('BM');
	b.writeUInt32LE(b.length, 2);
	b.writeUInt32LE(54, 10);
	b.writeInt32LE(w, 18);
	b.writeInt32LE(h, 22);
	b.writeUInt16LE(16, 28);
	for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) b.writeUInt16LE(at(x, y), 54 + (h - 1 - y) * row + 2 * x);
	return b;
}
const febmp = (files) => {
	const count = Buffer.alloc(4);
	count.writeUInt32LE(files.length);
	return Buffer.concat([count, ...files]);
};

const two = febmp([file(3, 2, (x, y) => (y === 0 ? [0x7c00, 0x03e0, 0x001f][x] : 0x7fff)), file(1, 1, () => 0x001f)]);
assert.deepEqual(bitmaps(two).map((b) => b.length), [70, 58], 'one after another, after their count');
assert.deepEqual(bitmaps(two.subarray(0, 40)), [], 'cut short: none');
assert.deepEqual(bitmaps(febmp([Buffer.from('not a picture at all')])), [], 'not a BMP: none');
const picture = bmp(bitmaps(two)[0]);
assert.deepEqual([picture.w, picture.h, ...picture.rgba.subarray(0, 12)], [3, 2, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255], 'the top row first, red green blue');

// a PNG that holds the pixels
const written = png(2, 1, new Uint8Array([1, 2, 3, 255, 4, 5, 6, 0]));
assert.equal(written.subarray(1, 4).toString(), 'PNG');
const data = written.subarray(written.indexOf('IDAT') + 4, written.indexOf('IEND') - 8);
assert.deepEqual([...inflateSync(data)], [0, 1, 2, 3, 255, 4, 5, 6, 0]);

// the pieces out of the pictures at their places, all as PNGs
const art = Array.from({ length: 83 }, () => file(1, 1, () => 0));
art[64] = file(640, 324, () => 0x1234);
art[81] = file(180, 30, () => 0x0456);
art[82] = file(180, 30, () => 0x7a00);
const css = sheet(febmp(art));
for (const name of ['plate', 'left-top', 'left-bar', 'left-bottom', 'right-top', 'right-bar', 'right-bottom', 'pill', 'pill-hot']) {
	assert(css.includes(`--art-${name}: url(data:image/png;base64,`), name);
}
art[81] = file(10, 10, () => 0);
assert.throws(() => sheet(febmp(art)), /not the menu's art/, 'another picture at a place: no sheet');

// the sheet in the repository is such a one
const committed = readFileSync(new URL('../web/landing-art.css', import.meta.url), 'utf8');
assert.equal(committed.match(/--art-[a-z-]+: url\(data:image\/png;base64,/g)?.length, 9, 'the committed sheet has the nine pieces');
console.log('landing-art: ok');
