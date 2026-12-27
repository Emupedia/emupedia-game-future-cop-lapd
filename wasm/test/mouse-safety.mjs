// The checks must never take the computer's own mouse. The browser's pointer lock does, even in a
// hidden browser (on Windows it moves and holds the real cursor), so every page the checks open
// has a stand-in for it (cdp.mjs). This looks at that: it asks for the lock only once it has seen
// that the stand-in is there.
//   node wasm/test/mouse-safety.mjs
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { launch } from './cdp.mjs';

const server = createServer((request, answer) => answer.end('<!doctype html><canvas id="game" width="640" height="480"></canvas><div id="over" style="position:fixed;left:0;top:0;width:50px;height:50px"></div>')).listen(0, '127.0.0.1');
const browser = await launch();
try {
	const page = await browser.page();
	await page.open(`http://127.0.0.1:${server.address().port}/`);
	await page.until('!!document.getElementById("game")', 10_000);
	// (before anything asks for a lock: the browser's own would take the mouse)
	for (const name of ['Element.prototype.requestPointerLock', 'Document.prototype.exitPointerLock', 'Keyboard.prototype.lock']) {
		assert(!(await page.evaluate(`String(${name})`)).includes('[native code]'), `${name} is a stand-in`);
	}
	await page.evaluate(`(() => {
		const canvas = document.getElementById('game');
		window.__seen = [];
		document.addEventListener('pointerlockchange', () => __seen.push('change ' + (document.pointerLockElement === canvas)));
		canvas.addEventListener('mousemove', (e) => __seen.push('move ' + e.movementX + ',' + e.movementY));
		canvas.requestPointerLock();
	})()`);
	await page.sleep(100);
	// as with the real one, the locked element gets the mouse wherever it is
	await page.hover(200, 200);
	await page.hover(10, 10); // over the other element
	await page.evaluate('document.exitPointerLock()');
	await page.sleep(100);
	const seen = await page.evaluate('__seen');
	assert.deepEqual([seen[0], seen.at(-1)], ['change true', 'change false'], `${seen}`);
	assert(seen.includes('move -190,-190'), `the movement reaches the locked element: ${seen}`);
	console.log('mouse-safety: ok');
} finally {
	await browser.close();
	server.close();
}
