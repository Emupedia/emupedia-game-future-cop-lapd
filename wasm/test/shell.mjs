// The Emupedia Shell around the game, in a browser:
//   node wasm/test/shell.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, save, skipMovies } from './game.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
const browser = await launch();
const pages = [];

/** A visit: the page loaded, the movies skipped, the menu up. */
const visit = async (options) => {
	const p = await browser.page(options);
	pages.push(p);
	await p.resize(1280, 960);
	await p.open(url);
	await begin(p);
	await skipMovies(p);
	return p;
};
/** A control of the shell's settings given a value, as a choice in the panel does. */
const set = (p, id, value, type = 'change') => p.evaluate(`(() => { const e = document.getElementById('${id}'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('${type}', { bubbles: true })); })()`);
/** The contents of the file `name` as the page keeps it, or nothing. */
const kept = (p, name) =>
	p.evaluate(`(() => {
		const key = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/${name}'));
		return key ? atob(localStorage.getItem(key)) : '';
	})()`);
// the page answers "yes" to confirm, and keeps what a download link would save in __export
const SAVING = `window.confirm = () => true;
	const click = HTMLAnchorElement.prototype.click;
	HTMLAnchorElement.prototype.click = function () {
		if (!this.download) return click.call(this);
		fetch(this.href).then((r) => r.arrayBuffer()).then((b) => { window.__export = Array.from(new Uint8Array(b)); });
	};`;
/** The bar's settings panel, opened or closed. */
const openPanel = (p) => p.evaluate(`document.getElementById('b-settings').click()`);
/** A click on the panel's row that says `text`; whether there is one. */
const row = (p, text) =>
	p.evaluate(`(() => {
		const r = [...document.querySelectorAll('#bar-panel .prow')].find((b) => b.textContent.includes(${JSON.stringify(text)}));
		r?.click();
		return !!r;
	})()`);

try {
	const p = await visit();
	assert(await p.evaluate(`!!document.querySelector('#stage:not([hidden]) #bar')`), 'the game bar is there');
	assert(await p.evaluate(`!!document.querySelector('.frame > canvas#game')`), 'the game is in the frame');
	const width = await p.evaluate(`document.getElementById('game').getBoundingClientRect().width`);
	assert(width > 1000, `the game fills the window, with the shell's style (${width} px wide)`);
	await openPanel(p);
	assert(await row(p, 'About'), 'About is listed');
	await openPanel(p); // closes it
	await p.click(158, 244); // PREFERENCES, in the game's picture
	await p.until('fcop.dialog()', 10_000);
	await p.key('Escape', 27);
	await p.until('!fcop.dialog()', 10_000);

	// the bar's sound, on the game's output
	await set(p, 'volume', '0', 'input');
	assert.equal(await p.evaluate('fcop.level()'), 0, 'the bar silences the game');
	await set(p, 'volume', '80', 'input');
	assert(Math.abs((await p.evaluate('fcop.level()')) - 0.8) < 0.01, 'and brings it back');
	// Scale 0.5x: a smaller picture, the mouse still on the menu, also after the window changes
	const size = (start) => p.evaluate(`[...document.getElementById('picturesize').options].find((o) => o.textContent.startsWith('${start}')).value`);
	await set(p, 'picturesize', await size('0.5x'));
	const halved = `document.getElementById('game').width < document.getElementById('game').clientWidth * devicePixelRatio * 0.55`;
	await p.until(halved, 5_000);
	await p.resize(1920, 1200);
	await p.sleep(1000);
	assert(await p.evaluate(halved), 'still halved in another window');
	await p.click(158, 244);
	await p.until('fcop.dialog()', 10_000);
	await p.key('Escape', 27);
	await p.until('!fcop.dialog()', 10_000);
	await p.resize(1280, 960);
	await set(p, 'picturesize', await size('1x'));
	await p.until(`document.getElementById('game').width === document.getElementById('game').clientWidth * devicePixelRatio`, 5_000);
	// a screen effect shows a picture
	await p.evaluate(`(() => { const s = document.getElementById('effect'); s.value = [...s.options].find((o) => o.value !== 'off').value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
	await p.until(`!!document.querySelector('.frame > canvas.display')`, 10_000);
	await p.sleep(2000);
	assert((await p.screenshot()).length > 100_000, 'the effect draws the menu, not black');
	await set(p, 'effect', 'off');

	// Saved Data: the saved game is listed, exported, forgotten, and imported again
	const q = await visit({ before: SAVING });
	await save(q, 'alpha', () => q.click(300, 228));
	const openSaved = async (page = q) => {
		if (await page.evaluate(`document.getElementById('b-settings').getAttribute('aria-expanded') === 'true'`)) await openPanel(page);
		await openPanel(page);
		assert(await row(page, 'Game'), 'the Game section');
		assert(await row(page, 'Saved Data'), 'its Saved Data');
	};
	await openSaved();
	assert(await q.evaluate(`document.getElementById('bar-panel').textContent.includes('alpha')`), 'the save is listed');
	await row(q, 'Export data');
	await q.until('window.__export', 10_000);
	const zip = await q.evaluate('window.__export');
	const reloaded = `document.getElementById('status')?.textContent === 'Click to play'`;
	await openSaved();
	await row(q, 'Forget data');
	await q.until(reloaded, 90_000);
	assert.equal(await kept(q, 'save.cfg'), '', 'forgotten');
	await begin(q);
	await skipMovies(q);
	await q.evaluate(`(() => {
		const input = document.getElementById('pick-import');
		const files = new DataTransfer();
		files.items.add(new File([new Uint8Array(${JSON.stringify(zip)})], 'save.zip'));
		input.files = files.files;
		input.dispatchEvent(new Event('change'));
	})()`);
	await q.until(reloaded, 90_000);
	assert((await kept(q, 'save.cfg')).includes('alpha'), 'the import brought the save back');
	// a browser that refuses storage: the game goes on
	const refused = await visit({ before: `Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError'); };` });
	await save(refused, 'gamma', () => refused.click(300, 228));
	await openSaved(refused);
	await row(refused, 'Export data');
	await refused.until(`/would not keep[^:]*save\\.cfg/.test(document.getElementById('toast').textContent)`, 5_000);
	assert.deepEqual(refused.errors, [], 'no errors in a page that keeps nothing');

	// Preferences without what a page cannot do; "Ok" leaves the frame rate following the screen
	const r = await visit();
	await r.click(158, 244);
	await r.until('fcop.dialog()', 10_000);
	for (const id of [0x7e03, 0x7e04, 0x7e20]) assert(!(await r.evaluate(`fcop.has(101, ${id})`)), `control ${id.toString(16)} is hidden`);
	assert(await r.evaluate('fcop.has(101, 0x7e21)'), 'Show FPS stays');
	assert(await r.evaluate('fcop.has(101, 0x7e01)'), 'the renderer can be chosen');
	await r.click(160, 440); // "Ok"
	await r.until('!fcop.dialog()', 10_000);
	assert(!(await kept(r, 'registry.txt')).includes('FrameRate'), 'the rate still follows the screen');
	// a registry as a native game folder could bring: the software renderer (which the page
	// takes) and 320x200 (which it does not: the page's Scale sizes the picture)
	const edited = await r.evaluate(`(() => {
		const k = Object.keys(localStorage).find((k) => k.endsWith('/registry.txt'));
		const text = atob(localStorage.getItem(k)).replace(/^Group = .*$/m, 'Group = sz:Software\\nRenderSize = dword:014000c8');
		localStorage.setItem(k, btoa(text));
		return text;
	})()`);
	assert.match(edited, /Group = sz:Software/);
	const s = await visit();
	await s.click(484, 303); // START
	await s.until('fcop.player().length === 3', 90_000); // in the mission
	assert.equal(await s.evaluate('fcop.depth()'), false, 'the software renderer');
	assert.deepEqual(await s.evaluate('Array.from(fcop.render())'), await s.evaluate(`[document.getElementById('game').width, document.getElementById('game').height]`), 'drawn at the window size');
	// back to the page's 3D renderer for what follows
	await s.evaluate(`(() => {
		const k = Object.keys(localStorage).find((k) => k.endsWith('/registry.txt'));
		localStorage.setItem(k, btoa(atob(localStorage.getItem(k)).replace(/^Group = .*$/m, 'Group = sz:3Dfx')));
	})()`);
	await s.open('about:blank');

	// the running game's settings, as the page reads and changes them
	const u = await visit();
	const keptHas = (name, text) => `atob(localStorage.getItem('fcop-file:FCopLAPD/${name}') ?? '').includes(${JSON.stringify(text)})`;
	await u.until('fcop.settings.state()', 10_000);
	await u.evaluate('fcop.settings.volume(1, 127)');
	await u.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
	await u.evaluate(`fcop.settings.bind(0, 0, fcop.settings.vk('KeyI'))`);
	await u.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 73`, 5_000);
	await u.until(`/\\bI\\s*$/.test(atob(localStorage.getItem('fcop-file:FCopLAPD/controls.txt') ?? '').split('\\n')[0])`, 5_000);
	await u.evaluate('fcop.settings.reset()');
	await u.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 38`, 5_000);

	// volumes and frame rate in the panel, one value with the game's own screens
	const w = await visit();
	await set(w, 'vol-music', '50', 'input');
	await w.until(keptHas('registry.txt', 'MusicVolume = dword:00000040'), 5_000);
	await set(w, 'vol-music', '100', 'input');
	await w.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
	// the game's own Audio screen moves the bar's slider
	await w.click(158, 244);
	await w.until('fcop.dialog()', 10_000);
	await w.click(209, 225); // "Audio"
	await w.sleep(1000);
	await w.click(265, 147); // the left end of Music Volume
	await w.click(159, 428); // "Ok"
	await w.until(`Number(document.getElementById('vol-music').value) < 10`, 5_000);
	// Preferences' frame rate shows in the bar
	await w.click(418, 311); // "Frame Rate"
	await w.sleep(800);
	await w.click(418, 325); // "Original"
	await w.click(160, 440); // "Ok"
	await w.until(`document.getElementById('smooth').value === '0'`, 5_000);
	// and the bar's choice is the game's
	await set(w, 'smooth', '60');
	await w.until(keptHas('registry.txt', 'FrameRate = dword:0000003c'), 5_000);
	await set(w, 'smooth', '0');
	await w.until(keptHas('registry.txt', 'FrameRate = dword:00000000'), 5_000);
	await w.click(484, 303); // START
	await w.until('fcop.depth()', 60_000);
	await w.sleep(5000);
	const count = () => w.evaluate('[fcop.frames(), performance.now()]');
	const [first, at] = await count();
	await w.sleep(4000);
	const [later, then] = await count();
	const rate = (later - first) / ((then - at) / 1000);
	assert(rate > 34 && rate < 41, `the original rate (${rate.toFixed(1)} pictures a second)`);
	// a new visit has both
	const again = await visit();
	await again.until(`document.getElementById('smooth').value === '0'`, 5_000);
	await again.until(`Number(document.getElementById('vol-music').value) < 10`, 5_000);

	// keys, redefined from the bar: the robot walks with the new one, and How to play
	const x = await visit();
	const openKeys = async (page) => {
		if (await page.evaluate(`document.getElementById('b-settings').getAttribute('aria-expanded') === 'true'`)) await openPanel(page);
		await openPanel(page);
		for (const text of ['Controls', 'Keyboard controls', 'Redefine keyboard keys']) assert(await row(page, text), text);
	};
	const forward = (page) => page.evaluate(`[...document.querySelectorAll('#bar-panel .prow')].find((r) => r.textContent.includes('Move forward'))?.textContent ?? ''`);
	const bound = `JSON.parse(fcop.settings.state()).keys[0][0]`;
	await x.until('fcop.settings.state()', 10_000);
	await openKeys(x);
	assert(await row(x, 'Move forward'), 'its row');
	await x.key('KeyW', 87, 'w');
	await x.until(`${bound} === 87`, 5_000);
	await openPanel(x); // closes it
	await x.click(484, 303); // START
	await x.until('fcop.depth()', 60_000);
	await x.sleep(8000);
	const place = () => x.evaluate('Array.from(fcop.player())');
	const moved = (a, b) => Math.hypot(a[0] - b[0], a[2] - b[2]) / 4096;
	const still = await place();
	await x.sleep(2000);
	assert(moved(still, await place()) < 0.05, 'standing still');
	// (with Ctrl held, the special weapon, as a player walks and shoots; let go with it held too)
	const key = (type) => x.evaluate(`window.dispatchEvent(new KeyboardEvent('${type}', { code: 'KeyW', key: 'w', ctrlKey: true }))`);
	await key('keydown');
	await x.sleep(1500);
	await key('keyup');
	const walked = moved(still, await place());
	assert(walked > 0.3, `the robot walks with the new key, Ctrl held (${walked.toFixed(2)})`);
	await x.sleep(1000);
	const after = await place();
	await x.sleep(2000);
	assert(moved(after, await place()) < 0.05, 'a key let go with Ctrl held is let go');
	const y = await visit();
	await y.until(`${bound} === 87`, 10_000);
	await openKeys(y);
	assert(await row(y, 'Reset the keys'), 'the reset row');
	await y.until(`${bound} === 38`, 5_000);
	await y.sleep(1000);
	assert((await forward(y)).includes('Up arrow'), 'the panel shows the default again');
	await openPanel(y);
	await openPanel(y);
	assert(await row(y, 'How to play'), 'How to play');
	assert(await y.evaluate(`document.getElementById('bar-panel').textContent.includes('pause menu')`), 'it names the pause key');

	// leaving a running game is asked about first
	await p.open('about:blank');
	assert.deepEqual(p.asked, ['beforeunload'], 'the shell asks before the page is left');

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell: ok');
} finally {
	await browser.close();
	server.kill();
}
