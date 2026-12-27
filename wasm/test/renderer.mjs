// Preferences' renderer in a browser: Software or WebGL2. The choice takes over at once, without
// loading the page again, and is kept: missions run with it (WebGL2: the game's 3D renderer, with
// a depth buffer; Software: the game's own, without). With either, the pause menu has the game
// behind it, dimmed.
//   node wasm/test/renderer.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { watchFlashes, flashes, begin, skipMovies, choose, press, pick, preferences, leave } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
// Preferences' renderer list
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
	/** Parts of the Video screen with pictures and no lettering of ours: the menu behind it, and
	 *  its frame's lines with the plate's margin, on both sides. */
	const PICTURES = [[40, 30, 600, 85], [100, 100, 120, 380], [520, 100, 540, 380]];
	/**
	 * How many of the neighbouring screen pixels that show one and the same pixel of the menu's
	 * 640x480 differ in those: none where a picture is stretched by the nearest pixel. (The
	 * lettering is drawn at the screen's own pixels, smoothed.)
	 */
	const soft = async () =>
		page.evaluate(`(async () => {
			const img = new Image();
			img.src = 'data:image/png;base64,${await page.screenshot()}';
			await img.decode();
			const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
			g.drawImage(img, 0, 0);
			const d = g.getImageData(0, 0, img.width, img.height).data;
			const box = document.getElementById('game').getBoundingClientRect();
			const s = Math.min(box.width / 640, box.height / 480) * devicePixelRatio;
			const left = (box.left + box.width / 2) * devicePixelRatio - 320 * s;
			const top = (box.top + box.height / 2) * devicePixelRatio - 240 * s;
			// the menu's pixel a screen pixel shows; none close to a border between two
			const of = (p, from) => { const u = (p + 0.5 - from) / s; return u % 1 > 0.05 && u % 1 < 0.95 ? Math.floor(u) : NaN; };
			let pairs = 0, differ = 0;
			for (const [x0, y0, x1, y1] of ${JSON.stringify(PICTURES)}) {
				for (let y = Math.ceil(top + y0 * s); y < top + y1 * s; y++) {
					for (let x = Math.ceil(left + x0 * s); x < left + x1 * s; x++) {
						if (of(x, left) !== of(x + 1, left)) continue;
						pairs++;
						const i = 4 * (y * img.width + x);
						if (Math.abs(d[i] - d[i + 4]) + Math.abs(d[i + 1] - d[i + 5]) + Math.abs(d[i + 2] - d[i + 6]) > 6) differ++;
					}
				}
			}
			return differ / pairs;
		})()`);
	/** Preferences: `renderer` chosen, "Ok". */
	const fromTheMenu = async (renderer) => {
		await preferences(page, 'video');
		assert(await page.evaluate(`fcop.has(101, ${RENDERER})`), 'Preferences has the renderer choice');
		const blurred = await soft();
		assert(blurred < 0.005, `the pictures of the menu and the dialog stay sharp pixels (${(100 * blurred).toFixed(1)}% smoothed)`);
		await press(page, 101, RENDERER);
		await page.sleep(600);
		await shot(`list-${renderer}`);
		await pick(page, 101, RENDERER, CHOICE[renderer]);
		await page.sleep(600);
		await shot(`chosen-${renderer}`);
		await press(page, 101, 1001); // "Ok"
		await leave(page);
		await page.sleep(1000);
	};
	/** The light of a part of the picture left of the pause menu: on average, and how uneven. */
	const light = async () =>
		page.evaluate(`(async () => {
			const img = new Image();
			img.src = 'data:image/png;base64,${await page.screenshot()}';
			await img.decode();
			const g = new OffscreenCanvas(160, 120).getContext('2d');
			g.drawImage(img, 0, 0, 160, 120);
			const d = g.getImageData(5, 15, 40, 90).data;
			const v = Array.from({ length: d.length / 4 }, (_, i) => (3 * d[4 * i] + 6 * d[4 * i + 1] + d[4 * i + 2]) / 10);
			return { mean: v.reduce((a, b) => a + b, 0) / v.length, spread: Math.max(...v) - Math.min(...v) };
		})()`);
	/** The first mission, until the player's robot stands in it; paused and resumed. */
	const mission = async (name) => {
		await page.click(484, 303); // START
		for (let k = 0; ; k++) {
			assert(k < 90, `the mission starts (${name})`);
			await page.sleep(1000);
			if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
			else if (await page.evaluate('fcop.state() === 4 && fcop.player().length === 3')) break;
		}
		await page.sleep(5000);
		const picture = await shot(`mission-${name}`);
		assert(picture.length > 200_000, `${name}: the mission is on the screen (${picture.length} bytes of picture)`);
		const playing = await light();
		await page.key('Escape', 27, 'Escape', 400); // (the software renderer draws ~11 a second)
		await page.until('fcop.dialog()', 10_000);
		await page.sleep(800);
		await shot(`paused-${name}`);
		const paused = await light();
		await page.key('Escape', 27, 'Escape', 400); // (the software renderer draws ~11 a second)
		await page.until('!fcop.dialog()', 10_000);
		await page.sleep(2000);
		const after = await light();
		assert(paused.spread > 20 && paused.mean > 0.2 * playing.mean && paused.mean < 0.65 * playing.mean, `${name}: the game dimmed behind the pause menu (${paused.mean.toFixed(0)} of ${playing.mean.toFixed(0)}, spread ${paused.spread.toFixed(0)})`);
		assert(after.mean > 0.75 * playing.mean, `${name}: and as bright as before after it (${after.mean.toFixed(0)} of ${playing.mean.toFixed(0)})`);
	};

	/** The gun's flashes beside the robot are glows, not static: the pictures while firing are
	 *  little more speckled there (pixels unlike both neighbours) than those before. */
	const cleanFire = async (name) => {
		const speckles = async () =>
			page.evaluate(`(async () => {
				const img = new Image();
				img.src = 'data:image/png;base64,${await page.screenshot()}';
				await img.decode();
				const g = new OffscreenCanvas(640, 480).getContext('2d', { willReadFrequently: true });
				g.imageSmoothingEnabled = false;
				g.drawImage(img, 0, 0, 640, 480);
				const d = g.getImageData(180, 260, 280, 120).data;
				let n = 0;
				for (let y = 0; y < 120; y++) for (let x = 1; x < 279; x++) {
					const i = 4 * (y * 280 + x);
					const off = (j) => Math.abs(d[i] - d[j]) + Math.abs(d[i + 1] - d[j + 1]) + Math.abs(d[i + 2] - d[j + 2]);
					if (off(i - 4) > 90 && off(i + 4) > 90) n++;
				}
				return n;
			})()`);
		const most = async (pictures) => {
			let worst = 0;
			for (let k = 0; k < pictures; k++, await page.sleep(130)) worst = Math.max(worst, await speckles());
			return worst;
		};
		const idle = await most(4);
		const firing = page.key('Space', 32, ' ', 2500);
		await page.sleep(200);
		const fired = await most(6);
		await shot(`firing-${name}`);
		await firing;
		assert(fired < 2 * idle, `${name}: the gun's flashes are not static (${fired} speckles beside it, ${idle} before)`);
	};

	/** Out of the mission by the pause menu's "Quit Mission", to the main menu. */
	const abort = async () => {
		await page.key('Escape', 27, 'Escape', 400); // (the software renderer draws ~11 a second)
		await page.until('fcop.dialog()', 10_000);
		await page.sleep(800);
		await press(page, 166, 1137); // "Quit Mission"
		await page.until('fcop.state() === -1', 60_000);
		await page.sleep(1500);
	};
	const depth = () => page.evaluate('fcop.depth()');

	// four missions, between them: each way of choosing (Preferences and the game bar, in the main
	// menu and in a paused mission), both ways, kept for the next visit, and the 3D renderer in a
	// game that started without it and again after it was closed
	await menu();
	await fromTheMenu('software');
	assert.match(await registry(), /Group = sz:Software/, 'the software renderer is kept');
	assert.match(await registry(), /Msaa = dword:00000000/, 'anti-aliasing is off where the player chose none');
	await mission('software');
	assert.equal(await depth(), false, 'drawn by the game’s software renderer at once');
	await cleanFire('software');
	await abort();
	await fromTheMenu('webgl');
	assert.match(await registry(), /Group = sz:3Dfx/, 'WebGL2 is kept as the game’s 3Dfx');
	await mission('webgl');
	assert.equal(await depth(), true, 'drawn by the 3D renderer at once');
	await abort();
	await fromTheMenu('software');
	// the next visit starts with it, from a registry as a native game folder could bring it, with
	// 320x200 (which the page does not take: its Scale sizes the picture)
	await page.evaluate(`(() => {
		const k = 'fcop-file:FCopLAPD/registry.txt';
		const text = atob(localStorage.getItem(k)).replace(/^RenderSize = .*\\n/m, '');
		localStorage.setItem(k, btoa(text.replace(/^Group = .*$/m, 'Group = sz:Software\\nRenderSize = dword:014000c8')));
	})()`);
	await menu();
	await mission('software-kept');
	assert.equal(await depth(), false, 'kept for the next visit');
	assert.match(await registry(), /RenderSize = dword:014000c8/, 'the registry as edited');
	assert.deepEqual(await page.evaluate('Array.from(fcop.render())'), await page.evaluate(`[document.getElementById('game').width, document.getElementById('game').height]`), 'drawn at the window size, not the registry’s');

	// the game bar's Video section chooses it too
	const bar = async (...rows) => {
		if (await page.evaluate(`document.getElementById('b-settings').getAttribute('aria-expanded') === 'true'`)) await page.evaluate(`document.getElementById('b-settings').click()`);
		await page.evaluate(`document.getElementById('b-settings').click()`);
		for (const text of rows) {
			await page.sleep(300);
			assert(await page.evaluate(`(() => { const r = [...document.querySelectorAll('#bar-panel .prow')].find((b) => b.textContent.includes(${JSON.stringify(text)}) && b.getAttribute('aria-disabled') !== 'true'); r?.click(); return !!r; })()`), `the bar's row "${text}" can be chosen`);
		}
		await page.sleep(300);
		await page.evaluate(`document.getElementById('b-settings').click()`);
	};

	// in a paused mission too: by the bar, and by Preferences from the pause menu
	const pause = async () => {
		await page.key('Escape', 27, 'Escape', 400);
		await page.until('fcop.dialog()', 10_000);
		await page.sleep(800);
	};
	/** Resumed with `renderer` chosen: it draws the same mission, the picture as whole as before. */
	const resume = async (name, three) => {
		await watchFlashes(page);
		await press(page, 166, 1138); // "Resume Game"
		await page.until('!fcop.dialog()', 10_000);
		await page.sleep(4000);
		assert.equal(await flashes(page), 0, `${name}: no flash going back to the game`);
		await shot(`resumed-${name}`);
		assert.equal(await depth(), three, `${name}: drawn by the renderer chosen`);
		const after = await light();
		assert(after.mean > 15 && after.spread > 60, `${name}: the mission on the screen, textured (light ${after.mean.toFixed(0)}, spread ${after.spread.toFixed(0)})`);
	};
	await pause();
	await bar('Video', 'Renderer', 'WebGL 2');
	await page.sleep(1000);
	await resume('webgl-by-the-bar', true);
	await pause();
	await press(page, 166, 0x7e0d); // "Video"
	await page.sleep(1200);
	await shot('paused-preferences');
	assert(await page.evaluate(`fcop.has(101, ${RENDERER})`), 'the pause menu’s Preferences offers the renderer');
	await choose(page, 101, RENDERER, CHOICE.software);
	await press(page, 101, 1001); // "Ok"
	await page.sleep(1200);
	await resume('software-by-preferences', false);
	/** `row` chosen on the bar while the mission is being played: it draws with it at once, with no
	 *  pause menu, and the game goes on. */
	const inPlay = async (name, row, three, [code, key]) => {
		await watchFlashes(page);
		await bar('Video', 'Renderer', row);
		await page.sleep(4000);
		assert.equal(await flashes(page), 0, `${name}: no flash while it changes`);
		await shot(`in-play-${name}`);
		assert.equal(await page.evaluate('fcop.dialog()'), false, `${name}: no pause menu`);
		assert.equal(await depth(), three, `${name}: drawn by the renderer chosen, while playing`);
		const now = await light();
		assert(now.mean > 15 && now.spread > 60, `${name}: the mission on the screen, textured (light ${now.mean.toFixed(0)}, spread ${now.spread.toFixed(0)})`);
		const place = () => page.evaluate('Array.from(fcop.player()).join()');
		const before = await place();
		await page.key(code, key, code, 800);
		assert.notEqual(await place(), before, `${name}: and the robot still walks`);
	};
	await inPlay('webgl', 'WebGL 2', true, ['ArrowUp', 38]);
	await inPlay('software', 'Software', false, ['ArrowDown', 40]);
	await abort();
	await bar('Video', 'Renderer', 'WebGL 2');
	await page.until(`atob(localStorage.getItem('fcop-file:FCopLAPD/registry.txt') ?? '').includes('Group = sz:3Dfx')`, 10_000);
	await mission('webgl-from-the-bar');
	assert.equal(await depth(), true, 'the bar chose the 3D renderer, in the menu');
	await shot('before-firing-webgl');
	const firing = page.key('Space', 32, ' ', 1500);
	await page.sleep(500);
	await shot('firing-webgl');
	await firing;
	// loaded for the 3D renderer, switched to the software one while playing
	await inPlay('software-from-webgl', 'Software', false, ['ArrowUp', 38]);
	await cleanFire('software-from-webgl');
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('renderer: ok');
} finally {
	await browser.close();
	server.kill();
}
