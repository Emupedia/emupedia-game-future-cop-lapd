// The software renderer's textured triangles in Rust (platform/sw_raster.rs) against the game's
// own code, triangle by triangle, on the pixels each leaves: in Precinct Assault and in the first
// Crime War mission, walking and turning about. Each triangle is compared as the type the game
// draws it with, and once more as another type in turn: so all fifteen are, the rare ones too.
// Then whole frames, through the walker above them (platform/sw_walk.rs): the screen and the
// drawing records each leaves.
//   node wasm/test/sw-raster.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, choose, press, preferences, leave } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
// the game's numbers of its triangle types, and those that fill most of its pictures
const TYPES = 15;
const COMMON = [2, 3, 8, 12];
// the whole frames compared in each mission, at least
const FRAMES = 40;

const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	await preferences(page, 'video');
	await choose(page, 101, 0x7e01, 0); // Renderer: Software
	await press(page, 101, 1001); // "Ok"
	await leave(page);
	await page.sleep(800);
	await page.evaluate('fcop.swMode(2)');

	/** The mission chosen, started and walked and turned through for a while. */
	const fly = async (name) => {
		await page.click(484, 303); // START
		for (let k = 0; ; k++) {
			assert(k < 90, `the mission starts (${name})`);
			await page.sleep(1000);
			if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
			else if (await page.evaluate('fcop.state() === 4 && fcop.player().length === 3')) break;
		}
		await page.sleep(3000);
		for (const [code, key] of [['ArrowUp', 38], ['ArrowLeft', 37], ['ArrowUp', 38], ['ArrowRight', 39], ['ArrowDown', 40]]) {
			await page.key(code, key, code, 3000);
		}
		// (the points of the 3D renderer's passes: never cleared here, they grew for as long as
		// one played)
		assert.equal(await page.evaluate('fcop.depthPoints()'), 0, 'the software renderer keeps no depth points');
		const counts = await page.evaluate('Array.from(fcop.swCounts())');
		assert.equal(counts.length, 2 * TYPES + 2, 'a count per type as drawn and per type in turn, the differing and the unknown');
		const own = counts.slice(0, TYPES);
		const inTurn = counts.slice(TYPES, 2 * TYPES);
		const [differed, unknown] = counts.slice(2 * TYPES);
		console.log(`${name}: as their own type so far ${own.map((n, t) => (n ? `${n} of ${t}` : '')).filter(Boolean).join(', ')}; each type at least ${Math.min(...inTurn)} times in turn; ${differed} differ; ${unknown} of no known type`);
		await page.evaluate('fcop.swMode(3)');
		// (a whole frame takes long to compare, and how long depends on the computer: the robot
		// walks until enough were)
		const compared = async () => (await page.evaluate('Array.from(fcop.swWalks())'))[0];
		const before = await compared();
		const moves = [['ArrowUp', 38], ['ArrowLeft', 37], ['ArrowDown', 40]];
		for (let k = 0; k < moves.length || (await compared()) - before < FRAMES; k++) {
			assert(k < 30, `whole frames are compared (${name})`);
			const [code, key] = moves[k % moves.length];
			await page.key(code, key, code, 2000);
		}
		const [frames, off, ...ways] = await page.evaluate('Array.from(fcop.swWalks())');
		await page.evaluate('fcop.swMode(2)');
		console.log(`${name}: ${frames} frames compared whole so far, ${off} differ; polygons by way ${ways.join(' ')}`);
		for (const line of page.logged.filter((l) => l.includes('sw: walk')).slice(0, 8)) console.log(line);
		return { own, inTurn, differed, unknown, frames, off, ways };
	};

	await page.click(506, 47); // "map": Precinct Assault
	await page.sleep(1000);
	const assault = await fly('Precinct Assault');
	// out by the pause menu's "Quit Mission"
	await page.key('Escape', 27, 'Escape', 400);
	await page.until('fcop.dialog()', 10_000);
	await page.sleep(800);
	await press(page, 166, 1137); // "Quit Mission"
	await page.until('fcop.state() === -1', 60_000);
	await page.sleep(1500);
	await page.click(506, 47); // "map": back to Crime War
	await page.sleep(1000);
	const all = await fly('Crime War');
	const total = (counts) => counts.reduce((a, b) => a + b, 0);
	assert(total(assault.own) > 500 && total(all.own) - total(assault.own) > 500, `both missions drew many triangles (${total(assault.own)}, ${total(all.own) - total(assault.own)})`);
	for (const type of COMMON) assert(all.own[type] > 100, `the game drew triangles of type ${type} (${all.own[type]})`);
	for (const [type, n] of all.inTurn.entries()) assert(n > 100, `type ${type} was compared (${n})`);
	assert.equal(all.unknown, 0, 'every type the game draws is known');
	assert.equal(all.differed, 0, 'every triangle leaves the same pixels as the game’s code');
	assert.equal(all.off, 0, 'every frame leaves the screen and the records as the game’s walker does');
	assert(assault.frames >= FRAMES && all.frames - assault.frames >= FRAMES, `frames of both missions were compared (${assault.frames}, ${all.frames - assault.frames})`);
	// the polygon drawer's ways a textured polygon can take (the varied ones): types 2...13, the
	// filler 0x40e9e0 (18) and the line by line ones (19)
	for (const way of [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 18, 19]) assert(all.ways[way] > 20, `the polygon drawer went way ${way} (${all.ways[way]})`);
	// the picture's copy to the screen, looked at as the frames were compared
	assert(all.ways[21] > 0 && all.ways[22] === 0, `the picture is copied to the screen as the game copies it (${all.ways[21]} copies, ${all.ways[22]} differ)`);
	assert.deepEqual(page.errors, [], 'no errors');
	console.log('sw-raster: ok');
} finally {
	await browser.close();
	server.kill();
}
