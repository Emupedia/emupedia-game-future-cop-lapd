// What a press of Action would work on is tinted a steady green (Preferences, "Highlight
// Interactables"), in a
// browser: a turret to claim, a lift, a console, a beacon and the floor of a spot, each with the
// robot put before it; unlit with the setting off (the turret also with the robot turned away),
// and the box in Preferences switches it.
//   node wasm/test/highlight.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures compared.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, press, preferences, leave } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const HIGHLIGHT = 6; // `set_effect`
const ACTOR = { lift: 10, prop: 11, turret: 36 };

const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();

/** A mission started from the main menu: `map` picks Precinct Assault (no briefing). */
async function mission(page, map) {
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	if (map) {
		await page.click(506, 47); // "map": Precinct Assault
		await page.sleep(1000);
	}
	await page.click(484, 303); // START
	for (let k = 0; ; k++) {
		assert(k < 90, 'the mission starts');
		await page.sleep(1000);
		if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
		else if (await page.evaluate('fcop.depth()')) break;
	}
	await page.sleep(4000);
}

const report = async (page) => JSON.parse(await page.evaluate('fcop.highlights()'));

/** The robot put `back` units short of (x, y, z), facing it (or turned `away`). */
async function stand(page, [x, y, z], back, yaw, away = false) {
	const a = (yaw * Math.PI * 2) / 4096;
	await page.evaluate('fcop.heal()');
	await page.evaluate(`fcop.place(${Math.round(x - Math.sin(a) * back)}, ${y}, ${Math.round(z - Math.cos(a) * back)}, ${away ? (yaw + 2048) % 4096 : yaw})`);
	await page.sleep(1200);
}

/** Lit things near (x, z). */
const near = (r, [x, , z]) => r.lit.filter((l) => Math.abs(l.at[0] - x) < 16384 && Math.abs(l.at[2] - z) < 16384);

// the parts of the picture (x, y, width, height) measured: the middle, where what can be used
// stands (guns firing elsewhere do not count), and, at the beacon, only the block it stands on:
// the beacon's own green cloud above it swells and fades whatever the highlight does
const MIDDLE = [320, 280, 640, 540];
const BLOCK = [320, 590, 640, 230];

/** Looks at the pixels of `area`. `changed`: how many differ from picture `off` to the first
 *  of `on`. `green`: how many turned green against `off` in every picture of `on` (a flickering
 *  light drops out). `spread`: how much the green added to those, on average, differs between the
 *  pictures of `on` (0: the same; a light pulsing to half would give 0.5). `shows`: how much of
 *  the light and dark of the thing under them is left (1: all, 0: a flat fill that hides it). */
function look(page, area, off, ...on) {
	return page.evaluate(`(async (pictures) => {
		const [o, ...shown] = await Promise.all(pictures.map(async (picture) => {
			const img = new Image();
			img.src = 'data:image/png;base64,' + picture;
			await img.decode();
			const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
			g.drawImage(img, 0, 0);
			return g.getImageData(${area}).data;
		}));
		const differ = (p, q, i) => Math.abs(3 * (q[i] - p[i]) + 6 * (q[i + 1] - p[i + 1]) + (q[i + 2] - p[i + 2])) > 80;
		const gain = (p, i) => p[i + 1] - o[i + 1] - (p[i] - o[i] + p[i + 2] - o[i + 2]) / 2;
		let changed = 0, green = 0;
		const added = shown.map(() => 0);
		let x = 0, y = 0, xx = 0, yy = 0;
		const bright = (p, i) => 3 * p[i] + 6 * p[i + 1] + p[i + 2];
		for (let i = 0; i < o.length; i += 4) {
			if (differ(o, shown[0], i)) changed++;
			if (shown.every((p) => gain(p, i) > 20)) {
				green++;
				shown.forEach((p, k) => (added[k] += gain(p, i)));
				const a = bright(o, i), b = bright(shown[0], i);
				x += a, y += b, xx += a * a, yy += b * b;
			}
		}
		const was = green * xx - x * x;
		const low = Math.min(...added), high = Math.max(...added);
		return { changed, green, spread: high ? (high - low) / high : 0, shows: was > 0 ? Math.sqrt(Math.max(0, green * yy - y * y) / was) : 0 };
	})(${JSON.stringify([off, ...on])})`);
}

/** `spot` lights a thing of kind `kind` (none: the floor) green in the picture, only while the
 *  robot faces it (`turning`: facing counts) and the setting is on. */
async function lights(page, name, spot, kind, back, turning, area = MIDDLE) {
	const shot = async (what) => {
		await page.evaluate('fcop.heal()');
		const picture = await page.screenshot();
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `${name}-${what}.png`), Buffer.from(picture, 'base64'));
		return picture;
	};
	let yaw;
	let found = [];
	for (yaw of [0, 1024, 2048, 3072]) {
		await stand(page, spot, back, yaw);
		found = near(await report(page), spot);
		if (found.length) break;
	}
	assert(found.length, `${name}: lit (${JSON.stringify(await report(page))})`);
	assert(found.some((l) => (kind ? l.actor === kind : l.floor)), `${name}: the right thing is lit: ${JSON.stringify(found)}`);
	assert((await report(page)).drawn > 0, `${name}: its drawing is marked`);

	await page.evaluate(`fcop.effect(${HIGHLIGHT}, 0)`);
	await page.sleep(500);
	assert.equal((await report(page)).lit.length, 0, `${name}: nothing lit with the setting off`);
	// (the camera settles after the robot is moved: wait for a picture that holds still)
	let first = await shot('off-1');
	await page.sleep(400);
	let off = await shot('off-2');
	for (let k = 0; k < 20 && (await look(page, MIDDLE, first, off)).changed > 2000; k++) {
		first = off;
		await page.sleep(400);
		off = await shot('off-2');
	}
	await page.evaluate(`fcop.effect(${HIGHLIGHT}, 1)`);
	await page.sleep(700);
	// (how much changes, and turns green, by itself: between the two unlit pictures)
	const still = await look(page, area, first, off);
	// (three moments, a third of a second or so apart: a pulsing light differs between them)
	const on = [];
	for (let k = 0; k < 3; k++) {
		on.push(await shot(`on-${k + 1}`));
		await page.sleep(400);
	}
	const { green, spread, shows } = await look(page, area, off, ...on);
	// (looking at the pictures held the page up: the game's frame then comes late, and a read before
	// it has seen the thing again finds nothing lit. So it is asked for a moment)
	let there = [];
	for (let k = 0; k < 10 && !(there = near(await report(page), spot)).length; k++) await page.sleep(100);
	assert(there.length, `${name}: the robot is still there: ${JSON.stringify(await report(page))}`);
	console.log(`${name}: ${green} pixels green, spread ${spread.toFixed(3)} (${still.green} turn green by themselves unlit), shows ${shows.toFixed(2)}`);
	assert(green > 2 * still.green + 1500, `${name}: green with the setting on`);
	// (on average over them: the camera sways, and the robot's police lights shine onto some)
	assert(spread < 0.15, `${name}: the light holds still`);
	assert(shows > 0.5, `${name}: the thing shows under the green`);

	if (turning) {
		await stand(page, spot, back, yaw, true);
		assert.deepEqual(near(await report(page), spot), [], `${name}: dark with the robot turned away`);
	}
}

try {
	const page = await browser.page();
	await page.resize(1280, 960);

	// the box in Preferences: there, on, and "Ok" keeps what it is set to
	const HIGHLIGHT_BOX = 0x7e00 + 0xff;
	const kept = () => page.evaluate(`(() => { const k = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/registry.txt')); return k ? atob(localStorage.getItem(k)) : ''; })()`);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	await preferences(page, 'video');
	assert(await page.evaluate(`fcop.has(101, ${HIGHLIGHT_BOX})`), 'the box is in Preferences');
	await page.sleep(500);
	await press(page, 101, 0x7eff); // "Highlight Interactables"
	await page.sleep(500);
	await press(page, 101, 1001); // "Ok"
	await leave(page);
	await page.sleep(1000);
	assert.match(await kept(), /HighlightInteractables = dword:00000000/, 'switched off, and kept');
	await page.evaluate(`fcop.effect(${HIGHLIGHT}, 1)`);

	// Precinct Assault: a turret to claim, a lift, a console at the base
	await mission(page, true);
	const things = (await report(page)).things;
	const turret = things.find((t) => t.what === 'turret' && t.note.startsWith('0/'));
	const lift = things.find((t) => t.what === 'lift');
	const console_box = things.find((t) => t.what === 'box' && t.note.endsWith('true'));
	assert(turret && lift && console_box, `things to test: ${JSON.stringify(things)}`);
	await lights(page, 'console', console_box.at, ACTOR.prop, 0, false);
	await lights(page, 'lift', lift.at, ACTOR.lift, 0, false);
	await lights(page, 'turret', turret.at, ACTOR.turret, 9000, true);
	assert.deepEqual(page.errors, [], 'no errors');

	// Crime War's first mission: the beacon before a one-time spot
	await mission(page, false);
	const beacon = (await report(page)).things.find((t) => t.what === 'box' && t.note.startsWith('4/'));
	assert(beacon, 'a one-time spot in the first mission');
	await lights(page, 'beacon', beacon.at, 30, 0, false, BLOCK);
	assert.deepEqual(page.errors, [], 'no errors');

	// the same spot with nothing at it: the floor under it
	await page.evaluate('fcop.bareSpots(true)');
	await lights(page, 'floor', beacon.at, null, 0, false, BLOCK);
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('highlight: ok');
} finally {
	await browser.close();
	server.kill();
}
