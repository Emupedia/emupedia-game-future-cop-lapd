// The page before the game in the main menu's look: the menu's plate, silver handles and pill
// button (landing-art.css), there from the start (no change once the game has loaded), and
// "Click to play" turning gold under the mouse.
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
	const page = await browser.page();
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
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('landing: ok');
} finally {
	await browser.close();
	server.kill();
}
