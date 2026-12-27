// Cuts the landing page's pieces of the main menu's look out of the game's menu art, once, into
// wasm/web/landing-art.css (the pictures inside it), so the page has them before it first paints:
//   node wasm/tools/landing-art.mjs <febmp.bin>
// The pictures are small parts of the game's art; they are kept in the repository (the user's
// choice). The game's own dialogs cut theirs as they run (src/platform/dialog/skin.rs).
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';

/** The BMP files of febmp.bin (a count, then the files); none if it is not that. */
export function bitmaps(bytes) {
	if (bytes.length < 4) return [];
	const all = [];
	let at = 4;
	for (let k = 0, count = bytes.readUInt32LE(0); k < count; k++) {
		if (at + 6 > bytes.length || bytes.toString('latin1', at, at + 2) !== 'BM') return [];
		const size = bytes.readUInt32LE(at + 2);
		if (size < 6 || at + size > bytes.length) return [];
		all.push(bytes.subarray(at, at + size));
		at += size;
	}
	return all;
}

/** A 16-bit BMP (5 bits a colour, the bottom row first) as { w, h, rgba }, the top row first. */
export function bmp(file) {
	const start = file.readUInt32LE(10), w = file.readInt32LE(18), h = file.readInt32LE(22);
	if (file.readUInt16LE(28) !== 16 || w <= 0 || h <= 0) throw new Error('not a 16-bit picture');
	const row = (w * 2 + 3) & ~3;
	const rgba = new Uint8Array(w * h * 4);
	for (let y = 0; y < h; y++) {
		for (let x = 0; x < w; x++) {
			const v = file.readUInt16LE(start + (h - 1 - y) * row + 2 * x);
			rgba.set([10, 5, 0].map((shift) => Math.floor((((v >> shift) & 31) * 255) / 31)), 4 * (y * w + x));
			rgba[4 * (y * w + x) + 3] = 255;
		}
	}
	return { w, h, rgba };
}

/** A PNG of w x h RGBA pixels. */
export function png(w, h, rgba) {
	const chunk = (kind, data) => {
		const body = Buffer.concat([Buffer.from(kind, 'latin1'), data]);
		const out = Buffer.alloc(body.length + 8);
		out.writeUInt32BE(data.length, 0);
		body.copy(out, 4);
		out.writeUInt32BE(crc32(body), body.length + 4);
		return out;
	};
	const header = Buffer.alloc(13);
	header.writeUInt32BE(w, 0);
	header.writeUInt32BE(h, 4);
	header.set([8, 6, 0, 0, 0], 8);
	const rows = Buffer.alloc((w * 4 + 1) * h);
	for (let y = 0; y < h; y++) rows.set(rgba.subarray(y * w * 4, (y + 1) * w * 4), y * (w * 4 + 1) + 1);
	return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header), chunk('IDAT', deflateSync(rows, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}

/** A picture of w x h whose pixel (x, y) is `from`'s at `at(x, y)`, as much as `shown(x, y)`. */
function picture(from, w, h, at, shown = () => 1) {
	const rgba = new Uint8Array(w * h * 4);
	for (let y = 0; y < h; y++) {
		for (let x = 0; x < w; x++) {
			const [u, v] = at(x, y);
			const to = 4 * (y * w + x);
			rgba.set(from.rgba.subarray(4 * (v * from.w + u), 4 * (v * from.w + u) + 3), to);
			rgba[to + 3] = Math.round(255 * shown(x, y));
		}
	}
	return `url(data:image/png;base64,${png(w, h, rgba).toString('base64')})`;
}

/** The menu's button without its letters, 60 x 30: its ends and a column between them, cut to
 *  the pill (the picture's dark backdrop would show as a box). */
function pill(button) {
	const radius = 11.5, middle = 3.5 + radius;
	const inside = (x, y) => {
		const px = x + 0.5, nearest = Math.min(Math.max(px, 3 + radius), 57 - radius);
		return Math.min(Math.max(radius - Math.hypot(px - nearest, y + 0.5 - middle) + 0.5, 0), 1);
	};
	return picture(button, 60, 30, (x, y) => [x < 20 ? x : x < 40 ? 20 + Math.floor((x - 20) / 10) : 160 + (x - 40), y], inside);
}

/** The style sheet's text, out of febmp.bin. */
export function sheet(febmp) {
	const all = bitmaps(febmp);
	const take = (index, width, height) => {
		const found = all[index] && bmp(all[index]);
		if (!found || found.w !== width || found.h !== height) throw new Error(`picture ${index} is not the menu's art (${width}x${height} wanted)`);
		return found;
	};
	const plate = take(64, 640, 324);
	const part = (x0, y0, w, h) => picture(plate, w, h, (x, y) => [x0 + x, y0 + y]);
	const art = {
		plate: part(120, 150, 200, 120),
		'left-top': part(0, 20, 60, 70),
		// (a length of bar between the screws: stretched, a screw became a smear)
		'left-bar': part(0, 110, 60, 90),
		'left-bottom': part(0, 240, 60, 70),
		'right-top': part(580, 20, 60, 70),
		'right-bar': part(580, 110, 60, 90),
		'right-bottom': part(580, 240, 60, 70),
		pill: pill(take(81, 180, 30)),
		'pill-hot': pill(take(82, 180, 30)),
	};
	const lines = Object.entries(art).map(([name, value]) => `\t--art-${name}: ${value};`);
	return `/* Pieces of the game's menu art for the landing page, made by wasm/tools/landing-art.mjs from\n   febmp.bin: not to be edited by hand. */\n#landing {\n${lines.join('\n')}\n}\n`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	if (!process.argv[2]) {
		console.error('usage: node wasm/tools/landing-art.mjs <febmp.bin>');
		process.exit(2);
	}
	const out = fileURLToPath(new URL('../web/landing-art.css', import.meta.url));
	writeFileSync(out, sheet(readFileSync(process.argv[2])));
	console.log(`written ${out}`);
}
