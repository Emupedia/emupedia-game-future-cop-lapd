// Keys and mouse buttons redefined from the game bar: the robot walks with them, they are kept
// for the next visit and reset from the bar; How to play; and in the same mission, the bar's frame
// rate.
//   node wasm/test/shell-keys.mjs     (after: node wasm/build.mjs --test)
import assert from 'node:assert/strict';
import { bar, set, openPanel, row } from './bar.mjs';

const { visit, pages, end } = await bar();
try {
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
	await set(x, 'smooth', '0'); // the bar's "Original" frame rate
	await x.click(484, 303); // START
	await x.until('fcop.depth()', 60_000);
	await x.sleep(8000);
	const place = () => x.evaluate('Array.from(fcop.player())');
	const moved = (a, b) => Math.hypot(a[0] - b[0], a[2] - b[2]) / 4096;
	const still = await place();
	const count = () => x.evaluate('[fcop.frames(), performance.now()]');
	const [first, at] = await count();
	await x.sleep(2000);
	const [later, then] = await count();
	assert(moved(still, await place()) < 0.05, 'standing still');
	// (and at the rate chosen in the bar, not the screen's: the game's own 37.5)
	const rate = (later - first) / ((then - at) / 1000);
	assert(rate > 34 && rate < 41, `the bar's frame rate is the mission's (${rate.toFixed(1)} pictures a second)`);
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
	// a mouse button does an action beside the keys: the right one, given "Move forward", walks
	await x.evaluate('fcop.settings.mouseBind(1, 0)');
	await x.until('JSON.parse(fcop.settings.state()).mouse[1] === 0', 5_000);
	await x.sleep(500);
	const button = (type, on) => x.evaluate(`${on}.dispatchEvent(new MouseEvent('${type}', { button: 2, bubbles: true }))`);
	const start = await place();
	await button('mousedown', `document.getElementById('game')`);
	await x.sleep(1500);
	await button('mouseup', 'window');
	assert(moved(start, await place()) > 0.3, `the robot walks with the right button (${moved(start, await place()).toFixed(2)})`);
	assert.equal(await x.evaluate(`JSON.parse(fcop.settings.state()).keys[0][0]`), 87, 'and keeps its key');
	await x.close();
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
	assert(await y.evaluate(`!!document.querySelector('#bar-panel .how-mouse svg.mouse')`), 'it draws the mouse and what its buttons do');

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell-keys: ok');
} finally {
	await end();
}
