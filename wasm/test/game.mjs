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
}

/** The white pixels in the window's top left corner, where Show FPS draws. */
export async function whiteInCorner(p) {
	return p.evaluate(`(async () => {
		const img = new Image();
		img.src = 'data:image/png;base64,${await p.screenshot()}';
		await img.decode();
		const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
		g.drawImage(img, 0, 0);
		const d = g.getImageData(8, 8, 240, 44).data;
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
