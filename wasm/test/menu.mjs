// The main menu in a browser: its screens, the mouse at any window size, Show FPS, Quit, Host
// and Join. (The movies: video.mjs; into a mission: mission.mjs.)
//   node wasm/test/menu.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what the menu looks like.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, openAndClose, part, whiteInCorner, chooseFps, press, preferences, openScreen, leave, MENU, SCREENS, GOLD, pixels } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
/** A further visit, the main menu up. Closed when done with: each runs the whole game. */
const visit = async () => {
	const p = await browser.page();
	await p.open(url);
	await begin(p);
	await skipMovies(p);
	return p;
};
try {
	// (what the page fetches is noted, for the Audio screen)
	const page = await browser.page({ before: 'window.__fetched = []; const plain = window.fetch; window.fetch = (u, ...a) => { __fetched.push(String(u)); return plain(u, ...a); };' });
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	// the first pictures are black: wait for one with the menu's detail (a black one packs small)
	let shot = await page.screenshot();
	for (const end = Date.now() + 90_000; shot.length <= 100_000 && Date.now() < end; ) {
		await page.sleep(500);
		shot = await page.screenshot();
	}
	if (process.env.SHOT) await writeFile(process.env.SHOT, Buffer.from(shot, 'base64'));
	assert(shot.length > 100_000, `the menu is painted, not a black canvas (${shot.length} bytes of picture)`);

	// a click opens Preferences and Escape closes it, whatever the window's size and the
	// display's scale (the mouse must find the button)
	for (const [width, height, scale] of [[1280, 960, 1], [1000, 900, 1], [1000, 900, 1.5]]) {
		await page.resize(width, height, scale);
		await page.sleep(500);
		await openAndClose(page);
	}

	await part('the button under the mouse', async () => {
		// the main menu's buttons turn gold under the mouse, as the dialogs' do
		await page.resize(1280, 960);
		const newGame = [68, 32, 248, 62];
		const gold = async (x, y) => {
			await page.mouseToFrame(x, y);
			await page.sleep(500);
			return pixels(page, newGame, GOLD);
		};
		const before = await gold(320, 240);
		const under = await gold(158, 47);
		const after = await gold(320, 240);
		assert(before < 50 && under > 300 && after < 50, `NEW GAME is gold under the mouse alone (${before} gold pixels before, ${under} under it, ${after} after)`);
	});

	await part('a dialog at the size of the window', async () => {
		// its lettering is drawn at the window's own pixels, also after a change of size
		await page.resize(1280, 960);
		await page.click(158, 244); // "Preferences"
		await page.until('fcop.dialog()', 10_000);
		const scale = () => page.evaluate('[fcop.dialogScale(), document.getElementById("game").height / 480]');
		for (const [width, height] of [[1280, 960], [1000, 750], [1344, 1008]]) {
			await page.resize(width, height);
			await page.sleep(800);
			const [drawn, window] = await scale();
			assert(Math.abs(drawn - window) < 0.01, `in a window ${width}x${height} the dialog is drawn at ${drawn} of its size, not ${window}`);
		}
		await page.key('Escape', 27);
		await page.until('!fcop.dialog()', 10_000);
		await page.resize(1280, 960);
	});

	await part('the screens’ words', async () => {
		// one width of letter and one spacing everywhere: what is said must fit its place as it is
		await page.resize(1280, 960);
		await preferences(page);
		const crowded = [];
		const note = async (name) => {
			await page.sleep(500);
			const found = await page.evaluate('fcop.crowded()');
			if (found) crowded.push(`${name}: ${found}`);
		};
		await note('preferences');
		for (const name of Object.keys(SCREENS)) {
			await openScreen(page, name);
			await note(name);
			if (name === 'video') {
				await press(page, 101, 0x7e13); // "Advanced Graphics..."
				await note('advanced graphics');
				await page.key('Escape', 27);
				await page.sleep(800);
			}
			await page.key('Escape', 27);
			await page.sleep(800);
		}
		await leave(page);
		for (const [name, y] of [['load', 77], ['save', 107]]) {
			await page.click(158, y);
			await page.until('fcop.dialog()', 10_000);
			await note(name);
			await page.key('Escape', 27);
			await page.until('!fcop.dialog()', 10_000);
		}
		assert.deepEqual(crowded, [], 'every word fits its place');
	});

	await part('sound', async () => {
		// sound goes out once the page has been clicked (the browser holds it back until then)
		const heard = await page.evaluate('fcop.audio()');
		await page.sleep(1000);
		assert((await page.evaluate('fcop.audio()')) > heard + 5, 'the sound output runs');
	});

	await part('the Audio screen', async () => {
		// the Audio screen does not fetch the missions (for menu music, which the browser has not)
		await preferences(page);
		const fetched = await page.evaluate('__fetched.length');
		await openScreen(page, 'audio');
		await page.sleep(2200);
		assert.deepEqual(await page.evaluate(`__fetched.slice(${fetched}).filter((u) => /missions/i.test(u))`), []);
		await page.key('Escape', 27);
		await page.sleep(500);
		await page.key('Escape', 27);
		await page.until('!fcop.dialog()', 10_000);
	});

	await part('the Preferences menu', async () => {
		// a screen a button, each closing back to the menu; "Back" leaves it
		await preferences(page);
		for (const name of Object.keys(SCREENS)) {
			await openScreen(page, name);
			const [, dialog, ok] = SCREENS[name];
			await page.key('Escape', 27);
			await page.until(`!fcop.has(${dialog}, ${ok})`, 10_000);
			await page.sleep(800);
			assert(await page.evaluate(`fcop.has(${MENU}, ${SCREENS.video[0]})`), `back in the menu from ${name}`);
		}
		await leave(page);
	});

	await part('Show FPS', async () => {
		// Preferences' drop-down puts the frame rate display in the chosen corner of the window
		const corners = async () => [await whiteInCorner(page, 1), await whiteInCorner(page, 2), await whiteInCorner(page, 3), await whiteInCorner(page, 4)];
		const without = await corners();
		for (const corner of [2, 3, 4, 1]) {
			await preferences(page, 'video');
			await chooseFps(page, corner);
			await press(page, 101, 1001); // "Ok"
			await leave(page);
			await page.sleep(1500);
			const gained = (await corners()).map((n, i) => n - without[i]);
			assert(gained[corner - 1] > 100 && gained.every((n, i) => i === corner - 1 || n < 50), `corner ${corner}: its white text there and nowhere else (${gained} pixels gained)`);
		}
	});

	// out of sight and back, it goes on
	await page.minimize();
	await page.sleep(1500);
	await page.restore();
	await openAndClose(page);
	assert.deepEqual(page.errors, [], 'no errors in the page');
	await page.close();

	await part('Quit', async () => {
		// Quit goes back to the landing page: the page loaded anew, without asking about leaving
		const quitting = await visit();
		await quitting.evaluate('window.__quitting = true'); // gone with this page
		await quitting.click(156, 304);
		await quitting.until('fcop.dialog()', 10_000); // "Do you really want to quit?"
		await quitting.click(278, 262); // "Yes"
		await quitting.until(`!window.__quitting && !document.getElementById('landing').hidden && document.getElementById('status').textContent === 'Click to play'`, 60_000);
		await quitting.sleep(1000);
		assert.deepEqual(quitting.errors, [], 'no errors on quitting');
		assert.deepEqual(quitting.asked, [], 'the browser did not ask about leaving');
		await quitting.close();
	});

	await part('Host and Join', async () => {
		// network play is not in the browser: its buttons must not break the page
		const net = await visit();
		for (const y of [161, 191]) {
			await net.click(156, y);
			await net.sleep(3000);
			await net.key('Escape', 27);
			await net.sleep(1500);
		}
		const frames = await net.evaluate('fcop.frames()');
		await net.sleep(2000);
		assert((await net.evaluate('fcop.frames()')) > frames, 'it goes on');
		assert.deepEqual(net.errors, [], 'no errors on Host and Join');
		await net.close();
	});

	// a browser that cannot pause WebAssembly is told so
	const bare = await browser.page({ before: 'delete WebAssembly.Suspending;' });
	await bare.open(url);
	await bare.until(`document.getElementById('status')?.textContent.includes('JSPI')`, 10_000);
	console.log('menu: ok');
} finally {
	await browser.close();
	server.kill();
}
