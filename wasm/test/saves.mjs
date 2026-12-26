// A saved game and the settings are there on the next visit:
//   node wasm/test/saves.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies, whiteInCorner } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();

/** A visit: the page loaded, the movies skipped, the menu up. */
const visit = async () => {
	const p = await browser.page();
	await p.resize(1280, 960);
	await p.open(url);
	await begin(p);
	await skipMovies(p);
	await p.sleep(12_000);
	return p;
};
/** The contents of the file `name` as the page keeps it, or nothing. */
const kept = (p, name) =>
	p.evaluate(`(() => {
		const key = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/${name}'));
		return key ? atob(localStorage.getItem(key)) : '';
	})()`);
/** The effects' volume in the kept registry. */
const volume = async (p) => /SfxVolume = dword:([0-9a-f]+)/.exec(await kept(p, 'registry.txt'))?.[1];
/** SAVE GAME: in the slot `choose` picks, under `name`. */
const save = async (p, name, choose) => {
	await p.click(157, 107); // "Save Game"
	await p.until('fcop.dialog()', 10_000);
	await choose();
	await p.sleep(500);
	for (const letter of name) await p.key(`Key${letter.toUpperCase()}`, letter.toUpperCase().charCodeAt(0), letter);
	await p.click(261, 272); // "Ok"
	await p.sleep(1000);
	await p.click(320, 262); // "Game Saved Successfully."
	await p.until('!fcop.dialog()', 10_000);
};
const openPreferences = async (p) => {
	await p.click(158, 244);
	await p.until('fcop.dialog()', 10_000);
};
/** The Audio screen, `change` done in it, "Ok". */
const audio = async (p, change) => {
	await p.click(209, 208); // "Audio"
	await p.sleep(1000);
	await change();
	await p.sleep(500);
	await p.click(159, 379); // "Ok"
	await p.sleep(1000);
};

try {
	const first = await visit();
	// Preferences: Show FPS on (a setting of the port's), and the effects louder (a setting the
	// game itself writes only as it ends, which a page never does)
	await openPreferences(first);
	await first.click(410, 67); // "Show FPS"
	await audio(first, () => first.click(491, 148)); // the right end of the effects' volume
	const louder = await volume(first);
	assert(louder, 'the volume is kept as the Audio screen closes');
	await first.click(160, 428); // "Ok"
	await first.until('!fcop.dialog()', 10_000);
	await save(first, 'alpha', () => first.click(300, 228)); // the first slot's name
	assert((await kept(first, 'save.cfg')).includes('alpha'), 'the saved game is kept');
	await first.open('about:blank');

	const second = await visit();
	assert((await whiteInCorner(second)) > 100, 'Show FPS is still on');
	await openPreferences(second);
	await audio(second, async () => {});
	assert.equal(await volume(second), louder, 'the volume was read back');
	await second.click(441, 428); // "Cancel"
	await second.until('!fcop.dialog()', 10_000);
	// into the second slot: the first visit's save is read, so the file still holds it
	await save(second, 'beta', async () => {
		await second.click(411, 228); // the list of slots
		await second.sleep(500);
		await second.click(246, 253); // the second
		await second.sleep(500);
		await second.click(300, 228); // and its name
	});
	const saves = await kept(second, 'save.cfg');
	assert(saves.includes('alpha') && saves.includes('beta'), 'both saved games are there');
	assert.deepEqual([...first.errors, ...second.errors], [], 'no errors in the pages');
	console.log(`saves: ok (effects volume ${louder})`);
} finally {
	await browser.close();
	server.kill();
}
