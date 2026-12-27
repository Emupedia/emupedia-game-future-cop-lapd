// The mouse captured (the bar's Capture mouse): the browser then tells only its movements, so the
// page keeps the pointer's place and draws it in the menus. A click on a mission captures it too,
// and the menu that opens gives it back.
//   node wasm/test/capture.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
// SHOTS=<folder> also saves the pictures.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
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
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	await page.open(url);
	await begin(page);
	await skipMovies(page);
	const captured = () => page.evaluate('!!document.pointerLockElement');
	const pointer = () => page.evaluate(`(() => { const p = document.getElementById('mouse-pointer'); if (!p || p.hidden) return null; const { left, top } = p.getBoundingClientRect(); return [left, top]; })()`);
	const rect = (id) => page.evaluate(`(() => { const e = document.getElementById('${id}'); if (!e) return null; const { left, top, right, bottom, width, height } = e.getBoundingClientRect(); return { left, top, right, bottom, width, height }; })()`);
	const shot = async (name) => {
		if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, `capture-${name}.png`), Buffer.from(await page.screenshot(), 'base64'));
	};

	// the menus leave the mouse free
	await page.click(320, 20);
	await page.sleep(500);
	assert(!(await captured()), 'a click on the menu does not capture the mouse');

	// the bar's button does
	const button = await rect('b-capture');
	assert(button?.width > 0, 'the bar has Capture mouse');
	const middle = [(button.left + button.right) / 2, (button.top + button.bottom) / 2];
	await page.hover(...middle);
	await page.sleep(500);
	await page.tap(...middle);
	await page.until('!!document.pointerLockElement', 5_000);

	// the pointer the page draws goes where the mouse is moved: to the picture's corner (moved
	// further than the canvas is wide, so it is there wherever it started), then to "Preferences"
	const box = await rect('game');
	await page.hover(box.right, box.bottom);
	await page.hover(box.left, box.top);
	const scale = Math.min(box.width / 640, box.height / 480);
	const preferences = [box.left + (box.width - 640 * scale) / 2 + 158 * scale, box.top + (box.height - 480 * scale) / 2 + 244 * scale];
	await page.hover(...preferences);
	await page.sleep(500);
	const drawn = await pointer();
	assert(drawn, 'a pointer is drawn while the mouse is captured');
	assert(Math.hypot(drawn[0] - preferences[0], drawn[1] - preferences[1]) < 4, `it is where the mouse was moved: ${drawn} for ${preferences}`);
	await shot('menu');
	// and a click lands there
	await page.tap(...preferences);
	await page.until('fcop.dialog()', 10_000);
	await page.sleep(800);
	assert(await page.evaluate('fcop.has(101, 0x7efc)'), 'Preferences has Mouse Turning');
	await shot('preferences');
	await page.key('Escape', 27);
	await page.until('!fcop.dialog()', 10_000);

	// let go: no pointer of ours
	await page.evaluate('document.exitPointerLock()');
	await page.until('!document.pointerLockElement', 5_000);
	assert.equal(await pointer(), null, 'the pointer goes with the capture');

	// a mission (Precinct Assault starts without a briefing): a click captures, and draws nothing
	await page.sleep(1500);
	await page.click(506, 47);
	await page.sleep(1000);
	await page.click(484, 303); // START
	for (let k = 0; ; k++) {
		assert(k < 90, 'the mission starts');
		await page.sleep(1000);
		if (await page.evaluate('fcop.video()')) await page.key('Space', 32, ' ');
		else if (await page.evaluate('fcop.depth()')) break;
	}
	await page.sleep(3000);
	await page.click(320, 240);
	await page.until('!!document.pointerLockElement', 5_000);
	assert.equal(await pointer(), null, 'the mission shows no pointer');
	// the mouse turns the robot: the way the arrow key does, and as far as it moved
	const heading = () => page.evaluate('fcop.heading()');
	const turned = (from, to) => ((to - from + 6144) % 4096) - 2048;
	let from = await heading();
	await page.key('ArrowRight', 39, 'ArrowRight', 500);
	await page.sleep(500);
	const byKey = turned(from, await heading());
	assert(Math.abs(byKey) > 100, `the arrow key turns: ${byKey}`);
	const centre = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
	from = await heading();
	for (let k = 1; k <= 6; k++) await page.hover(centre[0] + 50 * k, centre[1]);
	await page.sleep(500);
	const byMouse = turned(from, await heading());
	assert(Math.sign(byMouse) === Math.sign(byKey) && Math.abs(Math.abs(byMouse) - 300) <= 30, `300 to the right turns that far, the arrow's way: ${byMouse}, the arrow ${byKey}`);
	// the pause menu gives the mouse back
	await page.key('Escape', 27);
	await page.until('fcop.dialog()', 10_000);
	await page.until('!document.pointerLockElement', 5_000);
	await shot('pause');

	// with "Capture mouse on click" off, only the button captures
	await page.sleep(800);
	await page.key('Escape', 27);
	await page.until('!fcop.dialog()', 10_000);
	await page.evaluate(`document.getElementById('b-autocapture').click()`);
	await page.sleep(1500);
	await page.click(320, 240);
	await page.sleep(800);
	assert(!(await captured()), 'no capture by a click when that is off');

	assert.deepEqual(page.errors, [], 'no errors');
	console.log('capture: ok');
} finally {
	await browser.close();
	server.kill();
}
