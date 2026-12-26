// The graphics effects over the finished 3D picture (Advanced Graphics), in a browser: a mission
// with all of them kept switched on runs them, with nothing refused and its memory where it was;
// switched on one at a time in the running mission, each changes the picture the way it should
// (the heat shimmer needs something burning: it is seen to run when a mortar shell lands):
//   node wasm/test/effects.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures compared.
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
const SETTINGS = { AmbientOcclusion: 1, DynamicLights: 1, HeatDistortion: 1, Bloom: 1, Shadows: 2 };
const registry = ['[HKEY_LOCAL_MACHINE\\Software\\Electronic Arts\\Future Cop]', ...Object.entries(SETTINGS).map(([name, v]) => `${name} = dword:0000000${v}`), ''].join('\n');
// the settings as kept from an earlier visit; the program's memory is noted for the check
const before = `localStorage.setItem('fcop-file:FCopLAPD/registry.txt', ${JSON.stringify(Buffer.from(registry).toString('base64'))});
for (const name of ['instantiate', 'instantiateStreaming']) {
	const real = WebAssembly[name].bind(WebAssembly);
	WebAssembly[name] = async (...a) => { const r = await real(...a); const e = (r.instance ?? r).exports; if (e?.memory) window.__memory = e.memory; return r; };
}`;
// the passes (`glide::take_passes`)
const AO = 1, SUN_RAY = 2, SHADOW_MAP = 4, LIGHTS = 8, LIT_SMOKE = 16, HEAT = 32, BLOOM = 64;

const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
try {
	const page = await browser.page({ before });
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	await page.sleep(12_000);
	await page.click(506, 47); // "map": Precinct Assault, which starts without a briefing
	await page.sleep(1000);
	await page.click(484, 303); // START
	await page.until('fcop.depth()', 60_000);
	await page.sleep(3000);

	// everything on, as kept
	const megabytes = () => page.evaluate('window.__memory.buffer.byteLength / 1048576');
	const at_first = await megabytes();
	const frames = await page.evaluate('fcop.frames()');
	await page.evaluate('fcop.passes()');
	// (long enough for a list that grows every picture to show)
	for (let k = 0; k < 20 && !page.errors.length; k++) await page.sleep(1000);
	const clean = () => {
		assert.deepEqual(page.errors, [], 'no errors in the mission');
		assert.deepEqual(page.logged.filter((l) => /^warn:|GL_INVALID|WebGL:/.test(l)).slice(0, 8), [], 'nothing refused, no complaints of the graphics');
	};
	clean();
	assert((await page.evaluate('fcop.frames()')) - frames > 300, 'the mission goes on being drawn');
	const grown = (await megabytes()) - at_first;
	assert(grown < 200, `the memory stays where it was (grew by ${grown} MiB from ${at_first})`);
	const ran = await page.evaluate('fcop.passes()');
	// (the police lights light the ground and the smoke around them)
	for (const [name, bit] of [['ambient occlusion', AO], ['the shadow map', SHADOW_MAP], ['bloom', BLOOM], ['dynamic lights', LIGHTS], ['lit smoke', LIT_SMOKE]]) {
		assert(ran & bit, `${name} runs (the passes that did: ${ran})`);
	}

	// each effect alone, against the picture without it
	const shot = async (name) => {
		const picture = await page.screenshot();
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `${name}.png`), Buffer.from(picture, 'base64'));
		return picture;
	};
	for (let which = 0; which <= 4; which++) await page.evaluate(`fcop.effect(${which}, 0)`);
	await page.sleep(1500);
	for (const { name, which, value, bit, more } of [
		{ name: 'occlusion', which: 0, value: 1, bit: AO, more: 'darker' },
		{ name: 'screen-shadows', which: 4, value: 1, bit: SUN_RAY, more: 'darker' },
		{ name: 'shadow-map', which: 4, value: 2, bit: SHADOW_MAP, more: 'darker' },
		{ name: 'bloom', which: 3, value: 1, bit: BLOOM, more: 'brighter' },
		{ name: 'lights', which: 1, value: 1, bit: LIGHTS, more: 'brighter' },
	]) {
		const first = await shot(`${name}-off-1`);
		await page.sleep(500);
		const off = await shot(`${name}-off-2`);
		await page.evaluate('fcop.passes()');
		await page.evaluate(`fcop.effect(${which}, ${value})`);
		await page.sleep(700);
		const on = await shot(`${name}-on`);
		const did = await page.evaluate('fcop.passes()');
		await page.evaluate(`fcop.effect(${which}, 0)`);
		await page.sleep(700);
		const still = await change(page, first, off);
		const changed = await change(page, off, on);
		console.log(`${name}: ${changed[more]} pixels ${more} (${still[more]} by themselves)`);
		assert(did & bit, `${name} runs (the passes that did: ${did})`);
		assert(changed[more] > 3 * still[more] + 3000, `${name} makes the picture ${more}: ${JSON.stringify(changed)}, by itself ${JSON.stringify(still)}`);
		clean();
	}

	// the heat shimmer: over the fire of a mortar shell (Ctrl, player 1's special weapon)
	await page.evaluate('fcop.effect(2, 1)');
	await page.evaluate('fcop.passes()');
	let heat = 0;
	for (let shell = 0; shell < 6 && !(heat & HEAT); shell++) {
		await page.key('ControlLeft', 17, 'Control', 900);
		await page.sleep(1500);
		heat |= await page.evaluate('fcop.passes()');
	}
	assert(heat & HEAT, `the heat shimmer runs (the passes that did: ${heat})`);
	clean();
	console.log('effects: ok');
} finally {
	await browser.close();
	server.kill();
}

/** How many pixels got darker or brighter from one screenshot to the other. */
function change(page, from, to) {
	return page.evaluate(`(async () => {
		const read = async (picture) => {
			const img = new Image();
			img.src = 'data:image/png;base64,' + picture;
			await img.decode();
			const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
			g.drawImage(img, 0, 0);
			return g.getImageData(0, 0, img.width, img.height).data;
		};
		const a = await read('${from}'), b = await read('${to}');
		let darker = 0, brighter = 0;
		for (let i = 0; i < a.length; i += 4) {
			const d = (3 * (b[i] - a[i]) + 6 * (b[i + 1] - a[i + 1]) + (b[i + 2] - a[i + 2])) / 10;
			if (d < -6) darker++;
			else if (d > 6) brighter++;
		}
		return { darker, brighter };
	})()`);
}
