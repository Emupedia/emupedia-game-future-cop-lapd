// The game bar's Saved Data: a saved game listed, exported, forgotten and imported again, and a
// browser that keeps nothing.
//   node wasm/test/shell-data.mjs     (after: node wasm/build.mjs --test)
import assert from 'node:assert/strict';
import { bar, kept, openPanel, row } from './bar.mjs';
import { begin, save, skipMovies } from './game.mjs';

// the page answers "yes" to confirm, and keeps what a download link would save in __export
const SAVING = `window.confirm = () => true;
	const click = HTMLAnchorElement.prototype.click;
	HTMLAnchorElement.prototype.click = function () {
		if (!this.download) return click.call(this);
		fetch(this.href).then((r) => r.arrayBuffer()).then((b) => { window.__export = Array.from(new Uint8Array(b)); });
	};`;

const { visit, pages, end } = await bar();
try {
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
	await q.close();
	// a browser that refuses storage: the game goes on
	const refused = await visit({ before: `Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError'); };` });
	await save(refused, 'gamma', () => refused.click(300, 228));
	await openSaved(refused);
	await row(refused, 'Export data');
	await refused.until(`/would not keep[^:]*save\\.cfg/.test(document.getElementById('toast').textContent)`, 5_000);
	assert.deepEqual(refused.errors, [], 'no errors in a page that keeps nothing');
	await refused.close();

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell-data: ok');
} finally {
	await end();
}
