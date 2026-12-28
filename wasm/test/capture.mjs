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
import { begin, skipMovies, press, spot, preferences } from './game.mjs';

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

	// the Keyboard screen: a box chosen, a mouse button pressed: bound beside its key
	await preferences(page, 'keyboard');
	await page.sleep(700);
	const gun = await spot(page, 113, 0x409); // player 1's "Gun Weapon" box
	await page.click(...gun);
	await page.sleep(500);
	await page.rightClick(...gun);
	await page.sleep(800);
	await shot('keyboard');
	await press(page, 113, 1027); // "Ok"
	await page.sleep(1000);
	const kept = (name) => page.evaluate(`atob(localStorage.getItem('fcop-file:FCopLAPD/${name}') ?? '')`);
	assert.match(await kept('registry.txt'), /MouseButtons = sz:4,4,6,-,-/, 'the right button fires the gun now (and the left one still does)');
	assert.doesNotMatch(await kept('controls.txt'), /Mouse/, 'the box keeps its key');
	await page.key('Escape', 27);
	await page.until('!fcop.dialog()', 10_000);
	await page.sleep(800);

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
	const there = [box.left + (box.width - 640 * scale) / 2 + 158 * scale, box.top + (box.height - 480 * scale) / 2 + 244 * scale];
	await page.hover(...there);
	await page.sleep(500);
	const drawn = await pointer();
	assert(drawn, 'a pointer is drawn while the mouse is captured');
	assert(Math.hypot(drawn[0] - there[0], drawn[1] - there[1]) < 4, `it is where the mouse was moved: ${drawn} for ${there}`);
	await shot('menu');
	// and a click lands there
	await page.tap(...there);
	await page.until('fcop.dialog()', 10_000);
	await page.sleep(800);
	assert(await page.evaluate('fcop.has(0x7e01, 0x7ef8)'), 'Preferences has its Mouse screen');
	await shot('preferences');
	await page.key('Escape', 27);
	await page.until('!fcop.dialog()', 10_000);

	// let go: no pointer of ours
	await page.evaluate('document.exitPointerLock()');
	await page.until('!document.pointerLockElement', 5_000);
	// (the page hears of it a moment later)
	await page.until(`document.getElementById('mouse-pointer').hidden`, 5_000);

	// a shape of picture chosen (the bar's Aspect ratio: 4:3 in a wide window, bars at the sides):
	// the pointer is still drawn where the game has the mouse
	const shapes = async (clicks) => {
		for (let k = 0; k < clicks; k++) {
			await page.evaluate(`document.getElementById('b-aspect').click()`);
			await page.sleep(500);
		}
	};
	await page.resize(1600, 900);
	await page.sleep(800);
	await shapes(1); // from "Stretch to fill" to 4:3
	const boxed = await rect('game');
	assert(boxed.left > 100, `the picture has bars at its sides: ${boxed.left}`);
	const again = await rect('b-capture');
	await page.hover((again.left + again.right) / 2, (again.top + again.bottom) / 2);
	await page.sleep(500);
	await page.tap((again.left + again.right) / 2, (again.top + again.bottom) / 2);
	await page.until('!!document.pointerLockElement', 5_000);
	await page.hover(boxed.right, boxed.bottom);
	await page.hover(boxed.left, boxed.top);
	const to = [boxed.left + (158 * boxed.width) / 640, boxed.top + (244 * boxed.height) / 480];
	await page.hover(...to);
	await page.sleep(500);
	const shown = await pointer();
	await shot('bars');
	assert(shown && Math.hypot(shown[0] - to[0], shown[1] - to[1]) < 4, `with bars at the sides the pointer is drawn where the mouse is: ${shown} for ${to}`);
	await page.evaluate('document.exitPointerLock()');
	await page.until('!document.pointerLockElement', 5_000);
	await shapes(4); // back to "Stretch to fill"
	await page.resize(1280, 960);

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
	/** The heading once the robot has stopped turning. */
	const settled = async () => {
		for (let last = await heading(), k = 0; ; k++) {
			assert(k < 20, 'the robot stops turning');
			await page.sleep(300);
			const now = await heading();
			if (now === last) return now;
			last = now;
		}
	};
	let from = await settled();
	await page.key('ArrowRight', 39, 'ArrowRight', 500);
	const byKey = turned(from, await settled());
	assert(Math.abs(byKey) > 100, `the arrow key turns: ${byKey}`);
	const centre = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
	from = await settled();
	for (let k = 1; k <= 6; k++) await page.hover(centre[0] + 50 * k, centre[1]);
	const byMouse = turned(from, await settled());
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

	// "Use Mouse" off, on the pause menu's Mouse screen: a click captures no mouse, and a captured
	// one turns nothing
	await page.evaluate(`document.getElementById('b-autocapture').click()`); // on again
	await page.sleep(1500);
	await page.key('Escape', 27);
	await page.until('fcop.dialog()', 10_000);
	await page.sleep(800);
	await press(page, 166, 0x7ef8); // "Mouse"
	await page.until('fcop.has(0x7e02, 0x7ef9)', 10_000);
	await page.sleep(800);
	await shot('mouse');
	await press(page, 0x7e02, 0x7ef9); // "Use Mouse"
	await page.sleep(500);
	await shot('mouse-off');
	await press(page, 0x7e02, 1); // "Ok"
	await page.sleep(800);
	assert.match(await kept('registry.txt'), /UseMouse = dword:00000000/, 'switched off, and kept');
	await press(page, 166, 1138); // "Resume Game"
	await page.until('!fcop.dialog()', 10_000);
	await page.sleep(1500);
	await page.click(320, 240);
	await page.sleep(800);
	assert(!(await captured()), 'a click captures no mouse that is not used');
	await page.hover(...middle);
	await page.sleep(500);
	await page.tap(...middle); // the bar's Capture mouse
	await page.until('!!document.pointerLockElement', 5_000);
	from = await settled();
	for (let k = 1; k <= 6; k++) await page.hover(centre[0] + 50 * k, centre[1]);
	assert.equal(turned(from, await settled()), 0, 'and the mouse turns nothing');
	await page.evaluate('document.exitPointerLock()');
	await page.until('!document.pointerLockElement', 5_000);

	// the bar's "Steer with" is the same switch
	await page.until(`document.getElementById('control').value === '0'`, 5_000);
	const row = (text) => page.evaluate(`(() => { const r = [...document.querySelectorAll('#bar-panel .prow')].find((b) => b.textContent.includes(${JSON.stringify(text)})); r?.click(); return !!r; })()`);
	await page.evaluate(`document.getElementById('b-settings').click()`);
	for (const text of ['Controls', 'Steer with', 'Mouse']) {
		await page.sleep(400);
		assert(await row(text), `the bar's row "${text}"`);
	}
	await page.until(`atob(localStorage.getItem('fcop-file:FCopLAPD/registry.txt') ?? '').includes('UseMouse = dword:00000001')`, 10_000);
	await shot('steer');

	assert.deepEqual(page.errors, [], 'no errors');
	console.log('capture: ok');
} finally {
	await browser.close();
	server.kill();
}
