// A mission with every effect setting switched on, as a browser may have them kept: the effects
// need what a browser does not give, and must cost nothing there:
//   node wasm/test/effects.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOT=<file.png> also saves what the mission looks like.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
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
	const megabytes = () => page.evaluate('window.__memory.buffer.byteLength / 1048576');
	const at_first = await megabytes();
	const frames = await page.evaluate('fcop.frames()');
	// (long enough for a list that grows every picture to show)
	for (let k = 0; k < 30 && !page.errors.length; k++) await page.sleep(1000);
	assert.deepEqual(page.errors, [], 'no errors in the mission');
	assert((await page.evaluate('fcop.frames()')) - frames > 300, 'the mission goes on being drawn');
	const grown = (await megabytes()) - at_first;
	assert(grown < 200, `the memory stays where it was (grew by ${grown} MiB from ${at_first})`);
	if (process.env.SHOT) await writeFile(process.env.SHOT, Buffer.from(await page.screenshot(), 'base64'));
	console.log('effects: ok');
} finally {
	await browser.close();
	server.kill();
}
