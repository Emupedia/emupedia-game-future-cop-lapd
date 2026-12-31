// A browser can take a page's graphics away (the computer slept, the graphics driver reset,
// too many pages drawing in 3D). The game cannot make them again: it stops and says so, with
// Restart, instead of crashing when it next draws (seen live: an hour later, at a mission start).
// Wherever it happens: also while a movie plays (the player covered the message), while the game
// makes its shaders (that panicked), and with the mouse captured (Restart could not be clicked).
//   node wasm/test/context-lost.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser;
// ffmpeg is needed (FFMPEG or PATH). SHOTS=<folder> also saves a picture of the message.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { copyFile, mkdir, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, part } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
// a copy of the first movie only, so that the browser's own player plays it
const temp = await mkdtemp(join(tmpdir(), 'fcop-lost-'));
const videos = join(data, (await readdir(data)).find((name) => /^video$/i.test(name)));
await mkdir(join(temp, 'Video'));
for (const name of await readdir(videos)) {
	if (/^ea_logo\.mpg$/i.test(name)) await copyFile(join(videos, name), join(temp, 'Video', name));
}
execFileSync(process.execPath, [fileURLToPath(new URL('../tools/movies.mjs', import.meta.url)), '--data', temp, '--out', join(temp, 'copies')], { stdio: ['ignore', 'ignore', 'inherit'] });
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--movies', join(temp, 'copies'), '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();

// window.__loseAt = a WebGL call's name: the graphics go from inside the game's next such call,
// as at a driver reset between two of them
const LOSE_AT = `
const make = WebGL2RenderingContext.prototype.createShader;
WebGL2RenderingContext.prototype.createShader = function (...a) {
	if (window.__loseAt === 'createShader') {
		window.__loseAt = null;
		window.__lost = true;
		this.getExtension('WEBGL_lose_context').loseContext();
	}
	return make.apply(this, a);
};
`;
/** A visit of its own, the game begun: its movies play. */
const visit = async () => {
	const page = await browser.page({ before: LOSE_AT });
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	return page;
};
const lose = (page) => page.evaluate(`document.getElementById('game').getContext('webgl2').getExtension('WEBGL_lose_context').loseContext()`);
/** The page says what happened, nothing is over the message, and nothing crashed. */
const told = async (page) => {
	await page.sleep(2000);
	const said = await page.evaluate(`(() => { const o = document.getElementById('overlay'); return o && !o.hidden ? o.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`);
	assert.match(said, /graphics lost/i, 'the page says what happened');
	assert.equal(await page.evaluate(`!!document.getElementById('movie')`), false, 'no movie over the message');
	assert.equal(await page.evaluate('document.pointerLockElement?.id ?? null'), null, 'the mouse is free');
	assert.deepEqual(page.errors, [], 'no crash');
};

try {
	await part('while a movie plays', async () => {
		const page = await visit();
		await page.until(`document.getElementById('movie')?.currentTime > 0.5`, 60_000);
		await lose(page);
		await told(page);
		await page.close();
	});

	await part('while the game makes its shaders', async () => {
		const page = await visit();
		await skipMovies(page);
		await page.evaluate(`window.__loseAt = 'createShader'`);
		await page.click(484, 303); // START: the 3D renderer opens
		await page.until('window.__lost', 60_000);
		await told(page);
		await page.close();
	});

	await part('in a mission, the mouse captured', async () => {
		const page = await visit();
		await skipMovies(page);
		await page.click(484, 303);
		await page.until('fcop.state() === 4', 90_000);
		await page.sleep(2000);
		await page.click(320, 240); // a click on a mission captures the mouse
		await page.until('document.pointerLockElement', 10_000);
		await lose(page);
		await told(page);
		await page.close();
	});

	await part('in the menu', async () => {
		const page = await visit();
		await skipMovies(page);
		await lose(page);
		await page.sleep(2000);
		// (START, as the player would: the crash came from here)
		await page.click(484, 303);
		await page.sleep(10_000);
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, 'context-lost.png'), Buffer.from(await page.screenshot(), 'base64'));
		await told(page);
		assert.equal(await page.evaluate('fcop.level()'), 0, 'and is silent');

		// Restart loads the game afresh
		await page.evaluate(`document.getElementById('restart').click()`);
		await page.sleep(2000);
		await page.until(`document.getElementById('status')?.textContent === 'Click to play'`, 120_000);
	});
	console.log('context-lost: ok');
} finally {
	await browser.close();
	server.kill();
	await rm(temp, { recursive: true, force: true });
}
