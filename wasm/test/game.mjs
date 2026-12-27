// What the checks in a browser share: getting to the main menu, and reading its pictures.
import assert from 'node:assert/strict';

/** The page starts the game at the first click (so its movies are heard), and the game with its
 *  movies. */
export async function begin(p) {
	await p.until(`document.getElementById('status').textContent === 'Click to play'`, 90_000);
	await p.click(320, 240);
	await p.until('window.fcop?.video()', 90_000);
}

/** The movies before the menu: until none has played for a while. */
export async function skipMovies(p) {
	for (let quiet = 0, end = Date.now() + 60_000; quiet < 6; await p.sleep(500)) {
		assert(Date.now() < end, 'the movies end');
		const playing = await p.evaluate('fcop.video()');
		quiet = playing ? 0 : quiet + 1;
		// (Space ends a movie)
		if (playing) await p.key('Space', 32, ' ');
	}
	// the menu is painted a while after them (a black picture packs small)
	for (let end = Date.now() + 90_000; (await p.screenshot()).length <= 50_000; await p.sleep(500)) assert(Date.now() < end, 'the menu is painted');
	await p.sleep(1000);
}

/** Preferences' drop-down for the frame rate display: opened, and `choice` taken (0 off, 1 top
 *  left, 2 top right, 3 bottom left, 4 bottom right). */
export async function chooseFps(p, choice) {
	await p.click(FPS_LIST.x, FPS_LIST.y);
	await p.sleep(500);
	await p.click(FPS_LIST.x, FPS_LIST.first + FPS_LIST.row * choice);
	await p.sleep(500);
}
const FPS_LIST = { x: 453, y: 335, first: 350, row: 11 };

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
	await p.click(261, 272); // "Ok"
	await p.sleep(1000);
	await p.click(320, 262); // "Game Saved Successfully."
	await p.until('!fcop.dialog()', 10_000);
}
