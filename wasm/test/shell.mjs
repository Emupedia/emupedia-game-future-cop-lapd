// The Emupedia Shell around the game, in a browser:
//   node wasm/test/shell.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies } from './game.mjs';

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
	await p.sleep(12_000);
	return p;
};
/** A control of the shell's settings given a value, as a choice in the panel does. */
const set = (p, id, value, type = 'change') => p.evaluate(`(() => { const e = document.getElementById('${id}'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('${type}', { bubbles: true })); })()`);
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

	// leaving a running game is asked about first
	await p.open('about:blank');
	assert.deepEqual(p.asked, ['beforeunload'], 'the shell asks before the page is left');

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell: ok');
} finally {
	await browser.close();
	server.kill();
}
