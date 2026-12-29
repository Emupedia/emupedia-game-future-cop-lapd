// The page before the game in the main menu's look: the menu's plate, silver handles and pill
// button (landing-art.css), there from the start (no change once the game has loaded), and
// "Click to play" turning gold under the mouse. And the program kept for the next visit.
//   node wasm/test/landing.mjs     (after: node wasm/build.mjs, with or without --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	// (what the page asks the server for is noted)
	const page = await browser.page({ before: 'window.__fetched = []; const plain = window.fetch; window.fetch = (u, ...a) => { __fetched.push(String(u)); return plain(u, ...a); };' });
	await page.resize(1280, 960);
	await page.open(url);
	// (at the first picture the browser draws of it, before the game has loaded: before that the
	// stylesheet may still be on its way, and nothing is shown)
	await page.until(`performance.getEntriesByType('paint').length > 0 && !!document.querySelector('.lp-handle')`, 30_000);
	const early = await page.evaluate(`[getComputedStyle(document.querySelector('.lp-handle.left')).backgroundImage, getComputedStyle(document.querySelector('.lp-frame')).backgroundImage, document.getElementById('status').textContent]`);
	assert.match(early[0], /url\("data:image\/png/, 'the handles are there from the start');
	assert.match(early[1], /url\("data:image\/png/, 'and the plate');
	assert.notEqual(early[2], 'Click to play', 'looked at before the game had loaded');
	await page.until(`document.getElementById('status')?.textContent === 'Click to play'`, 120_000);
	const shot = async (name) => {
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `landing-${name}.png`), Buffer.from(await page.screenshot(), 'base64'));
	};
	await shot('plain');
	const style = (selector, property) => page.evaluate(`getComputedStyle(document.querySelector('${selector}'))['${property}']`);
	assert.match(await style('#status', 'borderImageSource'), /^url\(/, 'the button is the menu’s pill');
	assert.match(await style('.lp-handle.left', 'backgroundImage'), /url\(/, 'the handles are the menu’s');
	assert.match(await style('.lp-frame', 'backgroundImage'), /url\(/, 'and the plate');
	assert.equal(await style('.lp-frame', 'borderTopWidth'), '0px', 'without a border');
	const box = await page.evaluate(`(() => { const r = document.getElementById('status').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
	const before = await style('#status', 'borderImageSource');
	// (the pointer in the page's own pixels: the landing page covers the game's picture)
	await page.hover(box[0], box[1]);
	await page.sleep(500);
	await shot('hover');
	assert.notEqual(await style('#status', 'borderImageSource'), before, 'gold under the mouse');
	// on phones, upright and on their side: "Click to play" in the middle of its button, clear of the
	// round ends, and nothing wider than the screen
	await page.hover(1, 1);
	const wrong = [];
	for (const [width, height] of [[320, 568], [360, 800], [390, 844], [535, 978], [620, 900], [844, 390], [1280, 960]]) {
		await page.resize(width, height);
		await page.sleep(300);
		await shot(`${width}x${height}`);
		const [off, left, right, wider] = await page.evaluate(`(() => {
			const button = document.getElementById('status'), text = document.createRange();
			text.selectNodeContents(button);
			const b = button.getBoundingClientRect(), t = text.getBoundingClientRect(), page = document.getElementById('landing');
			return [(t.top + t.bottom) / 2 - (b.top + b.bottom) / 2, t.left - b.left, b.right - t.right, page.scrollWidth - page.clientWidth];
		})()`);
		if (Math.abs(off) > 2) wrong.push(`${width}x${height}: the text is ${off.toFixed(1)} below the middle`);
		if (left < 16 || right < 16) wrong.push(`${width}x${height}: the text is ${left.toFixed(0)} and ${right.toFixed(0)} from the button's ends`);
		if (wider > 0) wrong.push(`${width}x${height}: the page is ${wider} wider than the screen`);
	}
	assert.deepEqual(wrong, [], 'the button on small screens');
	// a later visit has the program from the browser's own keeping, not from the server
	await page.until(`caches.open('fcop-program-v1').then((c) => c.keys()).then((kept) => kept.length === 1)`, 30_000);
	await page.open(url);
	await page.until(`document.getElementById('status')?.textContent === 'Click to play'`, 120_000);
	assert.deepEqual(await page.evaluate(`__fetched.filter((u) => u.endsWith('.wasm'))`), [], 'the program is not asked for again');
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('landing: ok');
} finally {
	await browser.close();
	server.kill();
}
