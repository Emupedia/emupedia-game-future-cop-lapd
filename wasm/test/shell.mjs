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

	// leaving a running game is asked about first
	await p.open('about:blank');
	assert.deepEqual(p.asked, ['beforeunload'], 'the shell asks before the page is left');

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell: ok');
} finally {
	await browser.close();
	server.kill();
}
