// Into a mission from the main menu, in a browser: the 3D picture, its sound and frame rate, the
// models' animations at the original rate, and a Precinct Assault mission.
//   node wasm/test/mission.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what Precinct Assault looks like.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, press, pick, preferences, leave, part } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
/** A visit, the main menu up (`large`: at 1280 x 960). Closed when done with: each runs the whole
 *  game. */
const visit = async (large = true) => {
	const p = await browser.page();
	if (large) await p.resize(1280, 960);
	await p.open(url);
	await begin(p);
	await skipMovies(p);
	return p;
};
try {
	const page = await visit();
	// into the first mission: its 3D picture has a depth buffer (without it the walls, which are
	// drawn first, hid nothing). Noted while it loads: the sound's buffers, and how long the page
	// was busy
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
		const count = () => page.evaluate('[fcop.frames(), performance.now(), fcop.waits()]');
		const [frames, at, waits] = await count();
		await page.sleep(4000);
		const [later, then, waited] = await count();
		// the wait for the next picture sleeps, a few looks at the clock each: it does not spin
		const looks = (waited - waits) / ((then - at) / 1000);
		assert(looks < 600, `${looks.toFixed(0)} looks at the clock a second while waiting`);
		const rate = (later - frames) / ((then - at) / 1000);
		assert(rate > 55 && rate < 65, `${rate.toFixed(1)} pictures a second`);
	});
	assert.deepEqual(page.errors, [], 'no errors in the page');
	await page.close();

	await part('animations at the original frame rate', async () => {
		// models change pose in steps of several frames: blended between, at 37.5 frames a second too
		const walking = await visit();
		await preferences(walking, 'video');
		await press(walking, 101, 0x7e06); // "Frame Rate"
		await walking.sleep(800);
		await pick(walking, 101, 0x7e06, 0); // "Original"
		await walking.sleep(500);
		await press(walking, 101, 1001); // "Ok"
		await leave(walking);
		await walking.click(484, 303);
		await walking.until('fcop.depth()', 60_000);
		await walking.sleep(5000);
		const count = () => walking.evaluate('[fcop.blends(), fcop.frames(), performance.now(), fcop.waits()]');
		const walk = (type) => walking.evaluate(`window.dispatchEvent(new KeyboardEvent('${type}', { code: 'ArrowUp', key: 'ArrowUp' }))`);
		const [blends, frames, at, waits] = await count();
		await walk('keydown');
		await walking.sleep(4000);
		await walk('keyup');
		const [after, later, then, waited] = await count();
		const looks = (waited - waits) / ((then - at) / 1000);
		assert(looks < 600, `${looks.toFixed(0)} looks at the clock a second while waiting, at the original rate`);
		const rate = (later - frames) / ((then - at) / 1000);
		assert(rate > 34 && rate < 41, `at the original rate (${rate.toFixed(1)} pictures a second)`);
		assert(after - blends > 100, `the walking robot is drawn between its poses (${after - blends} blended models)`);
		await walking.close();
	});

	await part("a mission ended: the window lets go of the renderer's picture", async () => {
		// the 3D renderer closes and deletes its picture. A redraw before the next one (the movie's
		// first frame, a resize) drew the deleted picture: a panic with debug assertions, a freed
		// handle read without. Which comes first varies, so what the window holds is looked at
		const over = await visit();
		await over.click(484, 303);
		await over.until('fcop.state() === 4', 90_000);
		await over.sleep(2000);
		await over.evaluate('fcop.endMission(true)');
		await over.until('!fcop.depth()', 30_000);
		assert.equal(await over.evaluate('fcop.leftShown()'), false, 'the window does not still show the deleted picture');
		await over.sleep(2000);
		assert.deepEqual(over.errors, [], 'no errors after the mission');
		await over.close();
	});

	await part("a very wide window: the pictures' records stay inside the game's draw list", async () => {
		// the game makes room for 5024 records and never looks. Crime War mission 2 needs more at
		// its start, in a window dragged flat with the shadow map (which keeps its casters in it)
		const wide = await visit(false);
		await wide.evaluate('fcop.openMission(1)');
		for (let k = 0; k < 2; k++) {
			await wide.click(506, 47); // "map" there and back: the panel shows the mission
			await wide.sleep(1000);
		}
		await wide.evaluate('fcop.effect(4, 2)');
		await wide.click(484, 303);
		await wide.until('fcop.state() === 4', 90_000);
		await wide.sleep(2000);
		const [x, y, z] = await wide.evaluate('Array.from(fcop.player())');
		// (marked before the window is widened: the overfull list stopped the game at once)
		await wide.evaluate('fcop.markDrawList()');
		await wide.resize(3840, 200);
		await wide.sleep(1000);
		for (let yaw = 0; yaw < 4096; yaw += 256) {
			await wide.evaluate(`fcop.place(${x}, ${y}, ${z}, ${yaw}); fcop.heal()`);
			await wide.sleep(200);
		}
		assert.deepEqual(wide.errors, [], 'no errors in the wide view');
		// (a list written to its last record was written past: the game does not stop there)
		const [most, room] = await wide.evaluate('Array.from(fcop.drawList())');
		const from = `from ${x},${y},${z}: ${most} records, room for ${room}`;
		assert(most < room, `the list is not filled (${from})`);
		assert(most > 5024, `the view needs more than the game's own 5024 (${from})`);
		await wide.close();
	});

	await part('Precinct Assault', async () => {
		// Precinct Assault from a fresh page, the mouse moving while it loads
		const assault = await visit(false);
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
	console.log('mission: ok');
} finally {
	await browser.close();
	server.kill();
}
