// The pause menu in a browser: "Game Paused" over its buttons, which are one above the other (Resume, Abort, Display, Audio,
// Keyboard, Gamepad), each where it is clicked opening its own screen.
//   node wasm/test/pause.mjs     (after: node wasm/build.mjs --test)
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
// the buttons' middles, in the menu's 640x480 picture
const X = 320;
const BUTTON = { resume: 177, abort: 207, display: 236, audio: 265, keyboard: 294, gamepad: 324 };
// a control only that screen has: Preferences' Show FPS, the gamepad's Vibration box
const SHOW_FPS = 0x7e21;
const VIBRATION = 0x7e24;
// the heading "Game Paused"
const PAUSED = 0x7efd;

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
	await page.click(506, 47); // "map": Precinct Assault, which starts without a briefing
	await page.sleep(1000);
	await page.click(484, 303); // START
	for (let k = 0; ; k++) {
		assert(k < 90, 'the mission starts');
		await page.sleep(1000);
		if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
		else if (await page.evaluate('fcop.depth()')) break;
	}
	await page.sleep(3000);
	const shot = async (name) => {
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `pause-${name}.png`), Buffer.from(await page.screenshot(), 'base64'));
	};
	const pause = async () => {
		await page.key('Escape', 27);
		await page.until('fcop.dialog()', 10_000);
		await page.sleep(800);
	};
	const has = (dialog, id) => page.evaluate(`fcop.has(${dialog}, ${id})`);
	/** `name` clicked: the screen it opens, seen by `opened`, and closed again with Escape. */
	const opens = async (name, opened) => {
		await page.click(X, BUTTON[name]);
		await page.sleep(1200);
		await shot(name);
		assert(await opened(), `${name} opens its screen`);
		await page.key('Escape', 27);
		await page.sleep(800);
	};

	await pause();
	await shot('menu');
	const heading = await has(166, PAUSED);
	await opens('display', () => has(101, SHOW_FPS));
	await opens('keyboard', async () => (await has(113, 1027)) && !(await has(113, VIBRATION)));
	await opens('gamepad', () => has(113, VIBRATION));
	// Audio: a screen, neither of those
	await opens('audio', async () => (await has(152, 1104)) && !(await has(101, SHOW_FPS)));
	await page.click(X, BUTTON.resume);
	await page.until('!fcop.dialog()', 10_000);
	// Abort: back to the menu, with nothing of the mission
	await page.sleep(1000);
	await pause();
	await page.click(X, BUTTON.abort);
	await page.sleep(3000);
	await shot('aborted');
	assert(!(await has(101, SHOW_FPS)) && !(await has(113, 1027)), 'no screen of the pause menu after Abort');
	assert(heading, 'the menu says that the game is paused');
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('pause: ok');
} finally {
	await browser.close();
	server.kill();
}
