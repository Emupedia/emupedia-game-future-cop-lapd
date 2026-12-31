// A saved game and the settings are there on the next visit:
//   node wasm/test/saves.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, save, skipMovies, whiteInCorner, chooseFps, press, preferences, openScreen, leave } from './game.mjs';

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
/** The Audio screen of the Preferences menu, `change` done in it, "Ok". */
const audio = async (p, change) => {
	await openScreen(p, 'audio');
	await change();
	await p.sleep(500);
	await press(p, 152, 1104); // "Ok"
	await p.sleep(1000);
};

try {
	const first = await visit();
	// Preferences: the frame rate display at the bottom right (a setting of the port's), and the effects louder (a setting the
	// game itself writes only as it ends, which a page never does)
	await preferences(first, 'video');
	await chooseFps(first, 4);
	await press(first, 101, 1001); // "Ok"
	await first.sleep(800);
	await audio(first, () => first.click(491, 101)); // the right end of the effects' volume
	const louder = await volume(first);
	assert(louder, 'the volume is kept as the Audio screen closes');
	await leave(first);
	await save(first, 'alpha', () => first.click(300, 228)); // the first slot's name
	assert((await kept(first, 'save.cfg')).includes('alpha'), 'the saved game is kept');
	await first.open('about:blank');

	const second = await visit();
	assert((await whiteInCorner(second, 4)) > 100, 'the frame rate display is still at the bottom right');
	await preferences(second);
	await audio(second, async () => {});
	assert.equal(await volume(second), louder, 'the volume was read back');
	await leave(second);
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
	await second.open('about:blank');

	// A damaged save file: the slot last used (at 0x14) far outside the twenty. "Load Game" and
	// Enter used to read memory that is not there.
	const third = await browser.page({
		before: `try {
			const key = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/save.cfg'));
			const bytes = [...atob(localStorage.getItem(key))];
			bytes.splice(0x14, 4, '\\x00', '\\x00', '\\x00', '\\x01');
			localStorage.setItem(key, btoa(bytes.join('')));
		} catch {}`,
	});
	await third.resize(1280, 960);
	await third.open(url);
	await begin(third);
	await skipMovies(third);
	await third.click(158, 77); // "Load Game"
	await third.until('fcop.dialog()', 10_000);
	await third.sleep(500);
	await third.key('Enter', 13);
	await third.sleep(1500);
	assert.deepEqual(third.errors, [], 'no errors after "Load Game" with that file');
	await third.open('about:blank');

	// A damaged settings file: a character of several bytes in a saved value stopped the game at
	// every start.
	const fourth = await browser.page({
		before: `try {
			const key = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/registry.txt'));
			const line = '\\n[HKEY_LOCAL_MACHINE\\\\Software\\\\Electronic Arts\\\\Future Cop]\\nDamaged = hex(3):a\\xc3\\xa9\\n';
			localStorage.setItem(key, btoa(atob(localStorage.getItem(key)) + line));
		} catch {}`,
	});
	await fourth.resize(1280, 960);
	await fourth.open(url);
	await begin(fourth);
	await skipMovies(fourth);
	assert.deepEqual([...first.errors, ...second.errors, ...third.errors, ...fourth.errors], [], 'no errors in the pages');
	console.log(`saves: ok (effects volume ${louder})`);
} finally {
	await browser.close();
	server.kill();
}
