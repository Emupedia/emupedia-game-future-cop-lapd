// A browser can take a page's graphics away (the computer slept, the graphics driver reset,
// too many pages drawing in 3D). The game cannot make them again: it stops and says so, with
// Restart, instead of crashing when it next draws (seen live: an hour later, at a mission start).
//   node wasm/test/context-lost.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves a picture of the message.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies } from './game.mjs';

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
	await begin(page);
	await skipMovies(page);
	await page.sleep(12_000);

	await page.evaluate(`document.getElementById('game').getContext('webgl2').getExtension('WEBGL_lose_context').loseContext()`);
	await page.sleep(2000);
	const said = await page.evaluate(`(() => { const o = document.getElementById('overlay'); return o && !o.hidden ? o.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`);
	// (START, as the player would: the crash came from here)
	await page.click(484, 303);
	await page.sleep(10_000);
	if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, 'context-lost.png'), Buffer.from(await page.screenshot(), 'base64'));
	assert.deepEqual(page.errors, [], 'no crash');
	assert.match(said, /graphics/i, 'the page says what happened');
	assert.equal(await page.evaluate('fcop.level()'), 0, 'and is silent');

	// Restart loads the game afresh
	await page.evaluate(`document.getElementById('restart').click()`);
	await page.sleep(2000);
	await page.until(`document.getElementById('status')?.textContent === 'Click to play'`, 120_000);
	console.log('context-lost: ok');
} finally {
	await browser.close();
	server.kill();
}
