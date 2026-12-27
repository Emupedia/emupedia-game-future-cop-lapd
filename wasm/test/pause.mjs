// The pause menu in a browser: "Game Paused" over its buttons, which are one above the other (Resume, Video, Audio,
// Keyboard, Mouse, Gamepad, Abort), each where it is clicked opening its own screen; in the main menu's style:
// without the main menu's handles, and a button gold under the mouse.
//   node wasm/test/pause.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, press, spot, PAUSED as BUTTON } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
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
		await press(page, 166, BUTTON[name]);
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

	// the canvas's pictures from one moment on, seen at a column left of where the menu comes:
	// how many are one flat colour there (black, or the game's own fill): a flash
	const watch = () => page.evaluate(`(() => {
		const c = document.getElementById('game');
		const s = document.createElement('canvas'); s.width = 64; s.height = 48;
		const g = s.getContext('2d', { willReadFrequently: true });
		window.__flat = 0;
		window.__watch = true;
		const tick = () => {
			g.drawImage(c, 0, 0, 64, 48);
			const d = g.getImageData(4, 6, 12, 36).data;
			const [low, high] = [[255, 255, 255], [0, 0, 0]];
			for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k++) (low[k] = Math.min(low[k], d[i + k])), (high[k] = Math.max(high[k], d[i + k]));
			if (high.every((h, k) => h - low[k] < 6)) __flat++;
			if (window.__watch) requestAnimationFrame(tick);
		};
		tick();
	})()`);
	const flat = () => page.evaluate('((window.__watch = false), __flat)');
	/** The brightness of the pictures left part, a number a point. */
	const lights = async () =>
		page.evaluate(`(async () => {
			const img = new Image();
			img.src = 'data:image/png;base64,${await page.screenshot()}';
			await img.decode();
			const g = new OffscreenCanvas(160, 120).getContext('2d');
			g.drawImage(img, 0, 0, 160, 120);
			const d = g.getImageData(5, 15, 40, 90).data;
			return Array.from({ length: d.length / 4 }, (_, i) => 3 * d[4 * i] + 6 * d[4 * i + 1] + d[4 * i + 2]);
		})()`);
	/** `b` against `a`: how much of its brightness, and how alike its picture (1: the same). */
	const against = (a, b) => {
		const mean = (v) => v.reduce((x, y) => x + y, 0) / v.length;
		const [ma, mb] = [mean(a), mean(b)];
		let ab = 0, aa = 0, bb = 0;
		for (let i = 0; i < a.length; i++) (ab += (a[i] - ma) * (b[i] - mb)), (aa += (a[i] - ma) ** 2), (bb += (b[i] - mb) ** 2);
		return { light: mb / ma, alike: ab / Math.sqrt(aa * bb) };
	};

	const playing = await lights();
	await watch();
	await pause();
	const entering = await flat();
	await shot('menu');
	const paused = against(playing, await lights());
	const heading = await has(166, PAUSED);
	const handles = await count([196, 150, 236, 330], SILVER);
	// (no bright edge along the plate's top and left)
	const bevel = await count([0, 0, 640, 480], '(r, g, b) => Math.abs(r - 43) < 3 && Math.abs(g - 74) < 3 && Math.abs(b - 154) < 3');
	const [rx, ry] = await spot(page, 166, BUTTON.resume);
	const resume = [rx - 70, ry - 8, rx + 70, ry + 8];
	const plain = await count(resume, GOLD);
	await page.mouseToFrame(rx, ry);
	await page.sleep(600);
	await shot('hover');
	const gold = await count(resume, GOLD);
	await opens('video', () => has(101, SHOW_FPS));
	await opens('keyboard', async () => (await has(113, 1027)) && !(await has(113, VIBRATION)));
	await opens('mouse', async () => (await has(0x7e02, 0x7ef9)) && (await has(0x7e02, 0x7efc)));
	await opens('gamepad', () => has(113, VIBRATION));
	// Audio: a screen, neither of those
	await opens('audio', async () => (await has(152, 1104)) && !(await has(101, SHOW_FPS)));
	await watch();
	await press(page, 166, BUTTON.resume);
	await page.until('!fcop.dialog()', 10_000);
	await page.sleep(1000);
	const leaving = await flat();
	const resumed = against(playing, await lights());
	// Abort: back to the menu, with nothing of the mission
	await page.sleep(1000);
	await pause();
	await press(page, 166, BUTTON.abort);
	await page.sleep(3000);
	await shot('aborted');
	assert(!(await has(101, SHOW_FPS)) && !(await has(113, 1027)), 'no screen of the pause menu after Abort');
	assert(heading, 'the menu says that the game is paused');
	assert.equal(entering, 0, 'no flash going into the pause menu');
	assert.equal(leaving, 0, 'no flash going back to the game');
	assert(paused.light > 0.2 && paused.light < 0.65 && paused.alike > 0.75, `behind the menu the game, dimmed (${paused.light.toFixed(2)} of its light, ${paused.alike.toFixed(2)} alike)`);
	assert(resumed.light > 0.8 && resumed.alike > 0.7, `and the game as it was after (${resumed.light.toFixed(2)}, ${resumed.alike.toFixed(2)})`);
	assert(bevel < 100, `no border along the plate (${bevel} pixels of its old colour)`);
	assert(handles < 50, `no handle beside the menu: those are the main menu's alone (${handles} silver pixels)`);
	assert(plain < 50 && gold > 100, `the button under the mouse is gold (${plain} gold pixels before, ${gold} under it)`);
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('pause: ok');
} finally {
	await browser.close();
	server.kill();
}
