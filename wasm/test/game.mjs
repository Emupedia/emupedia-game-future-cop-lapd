// What the checks in a browser share: getting to the main menu, and reading its pictures.
import assert from 'node:assert/strict';

/** The page starts the game at the first click (so its movies are heard), and the game with its
 *  movies. */
export async function begin(p) {
	await p.until(`document.getElementById('status').textContent === 'Click to play'`, 90_000);
	await p.click(320, 240);
	await p.until('window.fcop?.video()', 90_000);
}

/** The movies before the menu, each ended with Space, until the menu is up: the game says so
 *  (state -1) and no movie plays, twice in a row. It takes clicks from then on. */
export async function skipMovies(p) {
	for (let up = 0, end = Date.now() + 90_000; up < 2; await p.sleep(100)) {
		assert(Date.now() < end, 'the movies end, the menu comes');
		const [playing, state] = await p.evaluate('[fcop.video(), fcop.state()]');
		up = !playing && state === -1 ? up + 1 : 0;
		if (playing) await p.key('Space', 32, ' ');
	}
	// and painted (a black picture packs small)
	for (let end = Date.now() + 90_000; (await p.screenshot()).length <= 50_000; await p.sleep(100)) assert(Date.now() < end, 'the menu is painted');
}

/** A part of a check, named in what it says when it fails; the check ends there. */
export async function part(name, check) {
	try {
		await check();
	} catch (error) {
		error.message = `${name}: ${error.message}`;
		throw error;
	}
}

/** Preferences opened from the main menu and closed with Escape: the menu takes the mouse and
 *  the keys. */
export async function openAndClose(p) {
	await p.click(158, 244); // "Preferences"
	await p.until('fcop.dialog()', 10_000);
	await p.key('Escape', 27);
	await p.until('!fcop.dialog()', 10_000);
}

// Controls of the game's dialogs by their ids, not by where they are: the dialog's template
// (101 the Video screen, 113 Keyboard and Gamepad, 152 Audio, 163 Load/Save, 166 the pause menu)
// and the control's.
const box = async (p, dialog, id) => {
	const r = await p.evaluate(`Array.from(fcop.controlBox(${dialog}, ${id}))`);
	assert.equal(r.length, 4, `dialog ${dialog} shows control ${id}`);
	return r;
};
/** A control's middle, in the menu's 640x480. */
export const spot = async (p, dialog, id) => {
	const [x0, y0, x1, y1] = await box(p, dialog, id);
	return [(x0 + x1) / 2, (y0 + y1) / 2];
};
/** A click on it. */
export const press = async (p, dialog, id) => p.click(...(await spot(p, dialog, id)));
/** A click on row `k` of its open drop-down list (11 a row, below the box). */
export const pick = async (p, dialog, id, k) => {
	const [x0, , x1, y1] = await box(p, dialog, id);
	await p.click((x0 + x1) / 2, y1 + 7 + 11 * k);
};
/** Its list opened and row `k` taken. */
export const choose = async (p, dialog, id, k) => {
	await press(p, dialog, id);
	await p.sleep(600);
	await pick(p, dialog, id, k);
	await p.sleep(600);
};

// The main menu's Preferences is a menu of its own, with a button a screen: the button, the
// screen's dialog and its "Ok".
export const MENU = 0x7e01;
export const SCREENS = {
	video: [0x7e0d, 101, 1001],
	audio: [0x7ef6, 152, 1104],
	keyboard: [0x7ef7, 113, 1027],
	mouse: [0x7ef8, 0x7e02, 1],
	gamepad: [0x7e0f, 113, 1027],
};
/** The pause menu's buttons (dialog 166). */
export const PAUSED = { resume: 1138, video: 0x7e0d, audio: 1139, keyboard: 1140, mouse: 0x7ef8, gamepad: 0x7e0f, abort: 1137 };

/** A screen of the Preferences menu, from the menu. */
export async function openScreen(p, name) {
	const [button, dialog, ok] = SCREENS[name];
	await press(p, MENU, button);
	await p.until(`fcop.has(${dialog}, ${ok})`, 10_000);
	await p.sleep(800);
}
/** Preferences in the main menu, and in it the screen `name`, when one is named. */
export async function preferences(p, name) {
	await p.click(158, 244); // "Preferences"
	await p.until(`fcop.has(${MENU}, ${SCREENS.video[0]})`, 10_000);
	await p.sleep(800);
	if (name) await openScreen(p, name);
}
/** The Preferences menu left by "Back" (a screen's "Ok" or Esc brings back the menu). */
export async function leave(p) {
	await p.sleep(800);
	await press(p, MENU, 2);
	await p.until('!fcop.dialog()', 10_000);
}

/** Preferences' drop-down for the frame rate display: `choice` taken (0 off, 1 top left, 2 top
 *  right, 3 bottom left, 4 bottom right). */
export const chooseFps = (p, choice) => choose(p, 101, 0x7e21, choice);

/** A gold pixel, as of a button under the mouse. */
export const GOLD = '(r, g, b) => r > 150 && g > 100 && b < 80 && r > g';

/** How many pixels of a part of the picture (its 640x480 coordinates) `is` is true of. */
export const pixels = (p, [x0, y0, x1, y1], is) =>
	p.screenshot().then((shot) => p.evaluate(`(async () => {
		const img = new Image();
		img.src = 'data:image/png;base64,${shot}';
		await img.decode();
		const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
		g.drawImage(img, 0, 0);
		const k = img.width / 640;
		const d = g.getImageData(${x0} * k, ${y0} * k, ${x1 - x0} * k, ${y1 - y0} * k).data;
		const is = ${is};
		let n = 0;
		for (let i = 0; i < d.length; i += 4) if (is(d[i], d[i + 1], d[i + 2])) n++;
		return n;
	})()`));

/** The white pixels of the frame rate display's text where `corner` (1...4, as above) has it. The
 *  game places it in its canvas's own pixels, which the page may show larger or smaller: 240 x 70
 *  of them (twice that from 900 rows on), 8 in from the corner's two edges. */
export async function whiteInCorner(p, corner = 1) {
	return p.evaluate(`(async () => {
		const img = new Image();
		img.src = 'data:image/png;base64,${await p.screenshot()}';
		await img.decode();
		const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
		g.drawImage(img, 0, 0);
		const canvas = document.getElementById('game'), box = canvas.getBoundingClientRect();
		const k = (box.width / canvas.width) * devicePixelRatio; // picture pixels a canvas pixel
		const s = canvas.height >= 900 ? 2 : 1;
		const x = ${corner} === 2 || ${corner} === 4 ? canvas.width - 240 * s - 8 : 8;
		const y = ${corner} > 2 ? canvas.height - 70 * s - 8 : 8;
		const d = g.getImageData(box.left * devicePixelRatio + x * k, box.top * devicePixelRatio + y * k, 240 * s * k, 22 * s * k).data;
		let n = 0;
		for (let i = 0; i < d.length; i += 4) if (d[i] > 240 && d[i + 1] > 240 && d[i + 2] > 240) n++;
		return n;
	})()`);
}

/** SAVE GAME in the menu: in the slot `choose` picks, under `name`. */
export async function save(p, name, choose) {
	await p.click(157, 107); // "Save Game"
	await p.until('fcop.dialog()', 10_000);
	await choose();
	await p.sleep(500);
	for (const letter of name) await p.key(`Key${letter.toUpperCase()}`, letter.toUpperCase().charCodeAt(0), letter);
	await press(p, 163, 1112); // "Ok"
	await p.sleep(1000);
	await p.click(320, 262); // "Game Saved Successfully."
	await p.until('!fcop.dialog()', 10_000);
}

/** From now on the canvas's pictures are watched at a column left of the middle: how many are one
 *  flat colour there (black, or the game's own fill), a flash. `flashes` ends it and tells. */
export const watchFlashes = (p) => p.evaluate(`(() => {
	const c = document.getElementById('game');
	const s = document.createElement('canvas'); s.width = 64; s.height = 48;
	const g = s.getContext('2d', { willReadFrequently: true });
	window.__flat = 0;
	window.__watch = true;
	const tick = () => {
		g.drawImage(c, 0, 0, 64, 48);
		const d = g.getImageData(4, 6, 12, 36).data;
		const [low, high] = [[255, 255, 255], [0, 0, 0]];
		for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k++) (low[k] = Math.min(low[k], d[i + k])), (high[k] = Math.max(high[k], d[i + k]));
		if (high.every((h, k) => h - low[k] < 6)) __flat++;
		if (window.__watch) requestAnimationFrame(tick);
	};
	tick();
})()`);
export const flashes = (p) => p.evaluate('((window.__watch = false), __flat)');
