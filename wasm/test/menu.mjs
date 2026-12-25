// The main menu in a browser, and into the first mission (the movies before the menu as H.264
// copies, made here with ffmpeg; the briefing as the original):
//   node wasm/test/menu.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what the menu looks like.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { execFileSync } from 'node:child_process';
import { copyFile, mkdir, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';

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
// every part is tried, and what failed is told at the end
const failures = [];
const part = async (name, check) => {
	try {
		await check();
	} catch (error) {
		failures.push(`${name}: ${error.message.split('\n').slice(0, 3).join(' ')}`);
	}
};
// the page starts the game at the first click (so its movies are heard), and the game with its
// movies
const begin = async (p) => {
	await p.until(`document.getElementById('status').textContent === 'Click to play'`, 90_000);
	await p.click(320, 240);
	await p.until('window.fcop?.video()', 90_000);
};
// the movies before the menu: until none has played for a while
const skipMovies = async (p) => {
	for (let quiet = 0, end = Date.now() + 60_000; quiet < 6; await p.sleep(500)) {
		assert(Date.now() < end, 'the movies end');
		const playing = await p.evaluate('fcop.video()');
		quiet = playing ? 0 : quiet + 1;
		// (Space ends a movie)
		if (playing) await p.key('Space', 32, ' ');
	}
};
// the Preferences button in the menu's 640x480 picture
const PREFERENCES = [158, 244];
try {
	// (what the page fetches is noted, for the Audio screen)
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
		assert(movie.at > 1 && movie.heard > 0 && movie.volume > 0, `it goes on, with sound (${JSON.stringify(movie)})`);
		assert.deepEqual(await page.evaluate(`__fetched.filter((u) => /(ea_logo|intro)\\.mpg/i.test(u))`), [], 'the originals are not downloaded');
		if (process.env.SHOT) await writeFile(process.env.SHOT.replace('.png', '-movie.png'), Buffer.from(await page.screenshot(), 'base64'));
	});
	await skipMovies(page);
	assert(await page.evaluate(`!document.querySelector('video')`), 'the player is gone');
	// the first pictures are black: wait for one with the menu's detail (a black one packs small)
	let shot = '';
	for (const end = Date.now() + 90_000; shot.length <= 100_000 && Date.now() < end; ) {
		await page.sleep(1000);
		shot = await page.screenshot();
	}
	if (process.env.SHOT) await writeFile(process.env.SHOT, Buffer.from(shot, 'base64'));
	assert(shot.length > 100_000, `the menu is painted, not a black canvas (${shot.length} bytes of picture)`);
	await page.sleep(2000);

	// a click opens Preferences and Escape closes it, whatever the window's size and the
	// display's scale (the mouse must find the button)
	const openAndClose = async () => {
		await page.click(...PREFERENCES);
		await page.until('fcop.dialog()', 10_000);
		await page.key('Escape', 27);
		await page.until('!fcop.dialog()', 10_000);
	};
	for (const [width, height, scale] of [[1280, 960, 1], [1000, 900, 1], [1000, 900, 1.5]]) {
		await page.resize(width, height, scale);
		await page.sleep(500);
		await openAndClose();
	}

	await part('sound', async () => {
		// sound goes out once the page has been clicked (the browser holds it back until then)
		const heard = await page.evaluate('fcop.audio()');
		await page.sleep(1000);
		assert((await page.evaluate('fcop.audio()')) > heard + 5, 'the sound output runs');
	});

	await part('the Audio screen', async () => {
		// the Audio screen does not fetch the missions (for menu music, which the browser has not)
		await page.click(...PREFERENCES);
		await page.until('fcop.dialog()', 10_000);
		const fetched = await page.evaluate('__fetched.length');
		try {
			await page.click(209, 208);
			await page.sleep(3000);
			assert.deepEqual(await page.evaluate(`__fetched.slice(${fetched}).filter((u) => /missions/i.test(u))`), []);
		} finally {
			await page.key('Escape', 27);
			await page.sleep(500);
			await page.key('Escape', 27);
			await page.until('!fcop.dialog()', 10_000);
		}
	});

	await part('Show FPS', async () => {
		// the box in Preferences puts the frame rate display in the window's top left corner
		await page.click(...PREFERENCES);
		await page.until('fcop.dialog()', 10_000);
		await page.click(410, 67);
		await page.sleep(500);
		await page.click(160, 428); // "Ok"
		await page.until('!fcop.dialog()', 10_000);
		await page.sleep(1500);
		const white = await page.evaluate(`(async () => {
			const img = new Image();
			img.src = 'data:image/png;base64,${await page.screenshot()}';
			await img.decode();
			const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
			g.drawImage(img, 0, 0);
			const d = g.getImageData(8, 8, 240, 44).data;
			let n = 0;
			for (let i = 0; i < d.length; i += 4) if (d[i] > 240 && d[i + 1] > 240 && d[i + 2] > 240) n++;
			return n;
		})()`);
		assert(white > 100, `its white text is there (${white} white pixels in the corner)`);
	});

	await part('a movie without a copy', async () => {
		// BRIEFING: the original, decoded by the game, and heard
		await page.click(339, 303);
		await page.until('fcop.video()', 30_000);
		await page.evaluate('fcop.peak()'); // from here on
		await page.sleep(2000);
		assert(await page.evaluate(`!document.querySelector('video')`), 'no player of the browser');
		const loudest = await page.evaluate('fcop.peak()');
		assert(loudest > 0.01, `it is heard (loudest sample ${loudest})`);
	});
	await skipMovies(page);

	// out of sight and back, it goes on
	await page.minimize();
	await page.sleep(1500);
	await page.restore();
	await openAndClose();
	// into the first mission: its 3D picture has a depth buffer (without it the walls, which are
	// drawn first, hid nothing)
	await page.resize(1280, 960);
	await page.sleep(500);
	// (noted while the mission loads: the sound's buffers, and how long the page was busy)
	await page.evaluate(`(() => {
		window.scheduled = [];
		window.busy = 0;
		const start = AudioBufferSourceNode.prototype.start;
		AudioBufferSourceNode.prototype.start = function (when) {
			window.scheduled.push([when, this.context.currentTime]);
			return start.call(this, when);
		};
		new PerformanceObserver((list) => { for (const e of list.getEntries()) window.busy += e.duration; }).observe({ entryTypes: ['longtask'] });
	})()`);
	await page.click(484, 303);
	await page.until('fcop.depth()', 60_000);
	await part('sound while the mission loads', async () => {
		await page.sleep(8000);
		const { scheduled, busy } = await page.evaluate('({ scheduled: window.scheduled, busy: window.busy })');
		assert(scheduled.length > 100, `the output goes on (${scheduled.length} buffers)`);
		// a buffer due before it was given plays at once, over the one before: stutter
		const late = scheduled.filter(([when, now]) => when < now - 0.001).length;
		assert.equal(late, 0, `${late} buffers given too late`);
		assert(busy < 2000, `the page gets its turns (${busy.toFixed(0)} ms in blocks of over 50 ms)`);
	});
	await part('sound in the mission', async () => {
		// the gun, fired for a few seconds, is heard
		await page.sleep(5000);
		await page.evaluate('fcop.peak()'); // from here on
		await page.evaluate(`window.dispatchEvent(new KeyboardEvent('keydown', { code: 'Space', key: ' ' }))`);
		await page.sleep(4000);
		await page.evaluate(`window.dispatchEvent(new KeyboardEvent('keyup', { code: 'Space', key: ' ' }))`);
		const loudest = await page.evaluate('fcop.peak()');
		assert(loudest > 0.01, `the gun is heard (loudest sample ${loudest})`);
	});
	await part('the frame rate', async () => {
		// with none chosen, the screen's: 60 pictures a second here, not the game's 37.5
		const count = () => page.evaluate('[fcop.frames(), performance.now()]');
		const [frames, at] = await count();
		await page.sleep(4000);
		const [later, then] = await count();
		const rate = (later - frames) / ((then - at) / 1000);
		assert(rate > 55 && rate < 65, `${rate.toFixed(1)} pictures a second`);
	});
	assert.deepEqual(page.errors, [], 'no errors in the page');

	await part('animations at the original frame rate', async () => {
		// models change pose in steps of several frames: blended between, at 37.5 frames a second too
		const walking = await browser.page();
		await walking.resize(1280, 960);
		await walking.open(url);
		await begin(walking);
		await skipMovies(walking);
		await walking.sleep(12_000);
		await walking.click(...PREFERENCES);
		await walking.until('fcop.dialog()', 10_000);
		await walking.click(418, 323); // "Frame Rate"
		await walking.sleep(800);
		await walking.click(418, 337); // "Original"
		await walking.sleep(500);
		await walking.click(160, 428); // "Ok"
		await walking.until('!fcop.dialog()', 10_000);
		await walking.click(484, 303);
		await walking.until('fcop.depth()', 60_000);
		await walking.sleep(5000);
		const count = () => walking.evaluate('[fcop.blends(), fcop.frames(), performance.now()]');
		const walk = (type) => walking.evaluate(`window.dispatchEvent(new KeyboardEvent('${type}', { code: 'ArrowUp', key: 'ArrowUp' }))`);
		const [blends, frames, at] = await count();
		await walk('keydown');
		await walking.sleep(4000);
		await walk('keyup');
		const [after, later, then] = await count();
		const rate = (later - frames) / ((then - at) / 1000);
		assert(rate > 34 && rate < 41, `at the original rate (${rate.toFixed(1)} pictures a second)`);
		assert(after - blends > 100, `the walking robot is drawn between its poses (${after - blends} blended models)`);
	});

	await part('Precinct Assault', async () => {
		// Precinct Assault from a fresh page, the mouse moving while it loads
		const assault = await browser.page();
		await assault.open(url);
		await begin(assault);
		await skipMovies(assault);
		await assault.sleep(12_000);
		await assault.click(506, 47); // "map": Precinct Assault
		await assault.sleep(1000);
		await assault.click(484, 303);
		for (let k = 0; k < 40; k++) {
			await assault.mouseToFrame(100 + (k % 10) * 40, 200);
			await assault.sleep(400);
		}
		if (process.env.SHOT) await writeFile(process.env.SHOT.replace('.png', '-assault.png'), Buffer.from(await assault.screenshot(), 'base64'));
		assert.deepEqual(assault.errors, [], 'no errors in a Precinct Assault mission');
		assert(await assault.evaluate('fcop.depth()'), 'in the mission');
	});

	await part('Quit', async () => {
		// Quit says the game has ended, and nothing more
		const quitting = await browser.page();
		await quitting.open(url);
		await begin(quitting);
		await skipMovies(quitting);
		await quitting.sleep(12_000);
		await quitting.click(156, 304);
		await quitting.until('fcop.dialog()', 10_000); // "Do you really want to quit?"
		await quitting.click(278, 262); // "Yes"
		await quitting.until(`document.getElementById('status').textContent !== ''`, 30_000);
		await quitting.sleep(1000);
		assert.match(await quitting.evaluate(`document.getElementById('status').textContent`), /has ended/);
		assert.deepEqual(quitting.errors, [], 'no errors on quitting');
	});

	await part('Host and Join', async () => {
		// network play is not in the browser: its buttons must not break the page
		const net = await browser.page();
		await net.open(url);
		await begin(net);
		await skipMovies(net);
		await net.sleep(12_000);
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
	});

	// a browser that cannot pause WebAssembly is told so
	const bare = await browser.page({ before: 'delete WebAssembly.Suspending;' });
	await bare.open(url);
	await bare.until(`document.getElementById('status')?.textContent.includes('JSPI')`, 10_000);
	assert.deepEqual(failures, [], 'every part');
	console.log('menu: ok');
} finally {
	await browser.close();
	server.kill();
	await rm(temp, { recursive: true, force: true });
}
