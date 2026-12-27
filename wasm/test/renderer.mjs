// Preferences' renderer in a browser: Software or WebGL2. The choice is kept and taken at the next
// load, where a mission runs with it (WebGL2: the game's 3D renderer, with a depth buffer;
// Software: the game's own, without).
//   node wasm/test/renderer.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures.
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
// Preferences' renderer list in the menu's 640x480 picture: the list, its first row, a row's height
const LIST = { x: 206, y: 127, first: 140, row: 11 };
const RENDERER = 0x7e01;
const CHOICE = { software: 0, webgl: 1 };

const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	const shot = async (name) => {
		const picture = await page.screenshot();
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `renderer-${name}.png`), Buffer.from(picture, 'base64'));
		return picture;
	};
	const menu = async () => {
		await page.open(url);
		await begin(page);
		await skipMovies(page);
	};
	const registry = () => page.evaluate(`atob(localStorage.getItem('fcop-file:FCopLAPD/registry.txt') ?? '')`);
	/** Preferences: `renderer` chosen, "Ok". */
	const choose = async (renderer) => {
		await page.click(158, 244); // "Preferences"
		await page.until('fcop.dialog()', 10_000);
		await page.sleep(1000);
		assert(await page.evaluate(`fcop.has(101, ${RENDERER})`), 'Preferences has the renderer choice');
		await page.click(LIST.x, LIST.y);
		await page.sleep(600);
		await shot(`list-${renderer}`);
		await page.click(LIST.x, LIST.first + LIST.row * CHOICE[renderer]);
		await page.sleep(600);
		await shot(`chosen-${renderer}`);
		await page.click(160, 440); // "Ok"
		await page.until('!fcop.dialog()', 10_000);
		await page.sleep(1000);
	};
	/** The first mission, until the player's robot stands in it. */
	const mission = async (name) => {
		await page.click(484, 303); // START
		for (let k = 0; ; k++) {
			assert(k < 90, `the mission starts (${name})`);
			await page.sleep(1000);
			if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
			else if (await page.evaluate('fcop.player().length === 3')) break;
		}
		await page.sleep(5000);
		const picture = await shot(`mission-${name}`);
		assert(picture.length > 200_000, `${name}: the mission is on the screen (${picture.length} bytes of picture)`);
	};

	await menu();
	await choose('software');
	assert.match(await registry(), /Group = sz:Software/, 'the software renderer is kept');
	assert.match(await registry(), /Msaa = dword:00000000/, 'anti-aliasing is off where the player chose none');
	await menu();
	await mission('software');
	assert.equal(await page.evaluate('fcop.depth()'), false, 'drawn by the game’s software renderer');

	await menu();
	await choose('webgl');
	assert.match(await registry(), /Group = sz:3Dfx/, 'WebGL2 is kept as the game’s 3Dfx');
	await menu();
	await mission('webgl');
	assert.equal(await page.evaluate('fcop.depth()'), true, 'drawn by the 3D renderer');
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('renderer: ok');
} finally {
	await browser.close();
	server.kill();
}
