// The pause menu in a browser: "Game Paused" over its buttons, which are one above the other (Resume, Abort, Display, Audio,
// Keyboard, Gamepad), each where it is clicked opening its own screen; in the main menu's style:
// its silver handles beside it, and a button gold under the mouse.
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

	/** How many pixels of a part of the picture (its 640x480 coordinates) `is` is true of. */
	const count = async ([x0, y0, x1, y1], is) =>
		page.evaluate(`(async () => {
			const img = new Image();
			img.src = 'data:image/png;base64,${await page.screenshot()}';
			await img.decode();
			const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
			g.drawImage(img, 0, 0);
			const k = img.width / 640;
			const d = g.getImageData(${x0} * k, ${y0} * k, ${x1 - x0} * k, ${y1 - y0} * k).data;
			const is = ${is};
			let n = 0;
			for (let i = 0; i < d.length; i += 4) if (is(d[i], d[i + 1], d[i + 2])) n++;
			return n;
		})()`);
	const SILVER = '(r, g, b) => r > 130 && g > 130 && b > 130 && Math.max(r, g, b) - Math.min(r, g, b) < 40';
	const GOLD = '(r, g, b) => r > 150 && g > 100 && b < 80 && r > g';

	await pause();
	await shot('menu');
	const heading = await has(166, PAUSED);
	const handles = await count([196, 150, 236, 330], SILVER);
	// (no bright edge along the plate's top and left)
	const bevel = await count([0, 0, 640, 480], '(r, g, b) => Math.abs(r - 43) < 3 && Math.abs(g - 74) < 3 && Math.abs(b - 154) < 3');
	const resume = [250, BUTTON.resume - 8, 390, BUTTON.resume + 8];
	const plain = await count(resume, GOLD);
	await page.mouseToFrame(X, BUTTON.resume);
	await page.sleep(600);
	await shot('hover');
	const gold = await count(resume, GOLD);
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
	assert(bevel < 100, `no border along the plate (${bevel} pixels of its old colour)`);
	assert(handles > 300, `the main menu's silver handle beside the menu (${handles} silver pixels)`);
	assert(plain < 50 && gold > 100, `the button under the mouse is gold (${plain} gold pixels before, ${gold} under it)`);
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('pause: ok');
} finally {
	await browser.close();
	server.kill();
}
