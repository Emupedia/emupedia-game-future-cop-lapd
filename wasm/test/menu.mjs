// The main menu in a browser:
//   node wasm/test/menu.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what the menu looks like.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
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
// the Preferences button in the menu's 640x480 picture
const PREFERENCES = [158, 244];
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	await page.open(url);
	await page.until('window.fcop?.frames() > 0', 90_000);
	// the first pictures are black: wait for one with the menu's detail (a black one packs small)
	let shot = '';
	for (const end = Date.now() + 90_000; shot.length <= 100_000 && Date.now() < end; ) {
		await page.sleep(1000);
		shot = await page.screenshot();
	}
	if (process.env.SHOT) await writeFile(process.env.SHOT, Buffer.from(shot, 'base64'));
	assert(shot.length > 100_000, `the menu is painted, not a black canvas (${shot.length} bytes of picture)`);
	await page.sleep(2000);

	// a click opens Preferences and Escape closes it, whatever the window's size and the
	// display's scale (the mouse must find the button)
	const openAndClose = async () => {
		await page.click(...PREFERENCES);
		await page.until('fcop.dialog()', 10_000);
		await page.key('Escape', 27);
		await page.until('!fcop.dialog()', 10_000);
	};
	for (const [width, height, scale] of [[1280, 960, 1], [1000, 900, 1], [1000, 900, 1.5]]) {
		await page.resize(width, height, scale);
		await page.sleep(500);
		await openAndClose();
	}

	// out of sight and back, it goes on
	await page.minimize();
	await page.sleep(1500);
	await page.restore();
	await openAndClose();
	assert.deepEqual(page.errors, [], 'no errors in the page');

	// a browser that cannot pause WebAssembly is told so
	const bare = await browser.page({ before: 'delete WebAssembly.Suspending;' });
	await bare.open(url);
	await bare.until(`document.getElementById('status')?.textContent.includes('JSPI')`, 10_000);
	console.log('menu: ok');
} finally {
	await browser.close();
	server.kill();
}
