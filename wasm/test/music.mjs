// Menu music in a browser: a track is heard on the main menu, the Audio screen lists the tracks,
// and of their mission files only the playing track's is fetched (not every one, to find them;
// the first mission's is read anyway as the renderer opens, for the PlayStation colours).
//   node wasm/test/music.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the Audio screen's picture.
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
const AUDIO = 152;
const FIRST_TRACK = 0x7e30; // the Audio screen's first track box

const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	let loudest = 0;
	for (let k = 0; k < 30 && loudest < 0.02; k++) {
		await page.evaluate('fcop.peak()'); // from here on
		await page.sleep(2000);
		loudest = await page.evaluate('fcop.peak()');
	}
	assert(loudest >= 0.02, `music on the menu (loudest sample ${loudest})`);
	const missions = await page.evaluate(`performance.getEntriesByType('resource').map((e) => new URL(e.name).pathname).filter((p) => /missions\\/[^./]+$/i.test(p) && !/(GlblData|M2C)$/.test(p))`);
	assert(missions.length <= 1, `only the playing track's mission is fetched (${missions.join(' ')})`);

	await page.click(158, 244); // "Preferences"
	await page.until('fcop.dialog()', 10_000);
	await page.sleep(800);
	await page.click(209, 225); // "Audio"
	await page.sleep(1500);
	if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, 'music-audio.png'), Buffer.from(await page.screenshot(), 'base64'));
	assert(await page.evaluate(`fcop.has(${AUDIO}, ${FIRST_TRACK})`), 'the Audio screen lists the tracks');
	assert(await page.evaluate(`fcop.has(${AUDIO}, ${FIRST_TRACK + 10})`), 'all eleven of them');
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('music: ok');
} finally {
	await browser.close();
	server.kill();
}
