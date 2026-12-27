// The movies in a browser: the ones before the menu as H.264 copies (made here with ffmpeg),
// the briefing, which has none, decoded by the game.
//   node wasm/test/video.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what a movie looks like.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { copyFile, mkdir, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, openAndClose, part } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
// copies of the two movies before the menu only: the rest play as the originals
const temp = await mkdtemp(join(tmpdir(), 'fcop-movies-'));
const videos = join(data, (await readdir(data)).find((name) => /^video$/i.test(name)));
await mkdir(join(temp, 'Video'));
for (const name of await readdir(videos)) {
	if (/^(ea_logo|intro)\.mpg$/i.test(name)) await copyFile(join(videos, name), join(temp, 'Video', name));
}
execFileSync(process.execPath, [fileURLToPath(new URL('../tools/movies.mjs', import.meta.url)), '--data', temp, '--out', join(temp, 'copies')], { stdio: ['ignore', 'ignore', 'inherit'] });
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--movies', join(temp, 'copies'), '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	// (what the page fetches is noted: a movie with a copy is not downloaded as the original)
	const page = await browser.page({ before: 'window.__fetched = []; const plain = window.fetch; window.fetch = (u, ...a) => { __fetched.push(String(u)); return plain(u, ...a); };' });
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await part('the movies', async () => {
		// the game opens with them: the H.264 copy plays, is heard, and the original stays unfetched
		await page.until('fcop.video()', 30_000);
		await page.sleep(2000);
		const movie = await page.evaluate(`(() => {
			const v = document.querySelector('video');
			return v && { from: v.currentSrc, at: v.currentTime, heard: v.webkitAudioDecodedByteCount, volume: v.volume };
		})()`);
		assert(movie?.from.endsWith('.mp4'), `the copy plays (${JSON.stringify(movie)})`);
		assert(await page.evaluate(`!!document.querySelector('.frame > video#movie')`), 'the movie plays inside the frame');
		assert(movie.at > 1 && movie.heard > 0 && movie.volume > 0, `it goes on, with sound (${JSON.stringify(movie)})`);
		assert.deepEqual(await page.evaluate(`__fetched.filter((u) => /(ea_logo|intro)\\.mpg/i.test(u))`), [], 'the originals are not downloaded');
		if (process.env.SHOT) await writeFile(process.env.SHOT.replace('.png', '-movie.png'), Buffer.from(await page.screenshot(), 'base64'));
	});
	await skipMovies(page);
	assert(await page.evaluate(`!document.querySelector('video')`), 'the player is gone');

	await part('a movie without a copy', async () => {
		// BRIEFING: the original, decoded by the game, and heard
		await page.click(339, 303);
		await page.until('fcop.video()', 30_000);
		await page.evaluate('fcop.peak()'); // from here on
		await page.sleep(2000);
		assert.equal(await page.evaluate(`document.querySelector('video')?.currentSrc ?? null`), null, 'no player of the browser');
		const loudest = await page.evaluate('fcop.peak()');
		assert(loudest > 0.01, `it is heard (loudest sample ${loudest})`);
	});
	await skipMovies(page);
	await openAndClose(page); // and the menu is back
	assert.deepEqual(page.errors, [], 'no errors in the page');
	console.log('video: ok');
} finally {
	await browser.close();
	server.kill();
	await rm(temp, { recursive: true, force: true });
}
