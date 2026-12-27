// What the checks of the Emupedia Shell around the game share (shell.mjs, shell-data.mjs,
// shell-keys.mjs): a server and a hidden browser, visits to the game, and the bar's panel.
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './cdp.mjs';
import { begin, skipMovies } from './game.mjs';

/** The server and the browser up. `visit`: the page loaded, the movies skipped, the menu up
 *  (close each when done with: every one runs the whole game, over a gigabyte each); `pages`:
 *  every visit, for their errors; `end`: browser and server stopped. */
export async function bar() {
	const data = process.env.FCOP_DATA;
	if (!data) {
		console.error('set FCOP_DATA to your game data folder');
		process.exit(2);
	}
	const server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
	const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
	const browser = await launch();
	const pages = [];
	const visit = async (options) => {
		const p = await browser.page(options);
		pages.push(p);
		await p.resize(1280, 960);
		await p.open(url);
		await begin(p);
		await skipMovies(p);
		return p;
	};
	const end = async () => {
		await browser.close();
		server.kill();
	};
	return { visit, pages, end };
}

/** A control of the shell's settings given a value, as a choice in the panel does. */
export const set = (p, id, value, type = 'change') => p.evaluate(`(() => { const e = document.getElementById('${id}'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('${type}', { bubbles: true })); })()`);
/** The contents of the file `name` as the page keeps it, or nothing. */
export const kept = (p, name) =>
	p.evaluate(`(() => {
		const key = Object.keys(localStorage).find((k) => k.toLowerCase().endsWith('/${name}'));
		return key ? atob(localStorage.getItem(key)) : '';
	})()`);
/** The bar's settings panel, opened or closed. */
export const openPanel = (p) => p.evaluate(`document.getElementById('b-settings').click()`);
/** A click on the panel's row that says `text`; whether there is one. */
export const row = (p, text) =>
	p.evaluate(`(() => {
		const r = [...document.querySelectorAll('#bar-panel .prow')].find((b) => b.textContent.includes(${JSON.stringify(text)}));
		r?.click();
		return !!r;
	})()`);
