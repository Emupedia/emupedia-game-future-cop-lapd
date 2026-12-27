// The landing page in the main menu's look: its metal plate, silver handles and pill button, cut
// from the data's febmp.bin (the menu art: a count, then BMP files one after another, as the
// game's own dialogs use it, src/platform/dialog/skin.rs). Nothing of the art is in the page:
// without it the page keeps the look its style sheet draws.

/** (place in febmp.bin, width, height) */
const PLATE = [64, 640, 324];
const BUTTON = [81, 180, 30];
const HOT = [82, 180, 30];

/** The BMP files of febmp.bin; none if it is not that. */
export function bitmaps(bytes) {
	if (bytes.length < 4) return [];
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const all = [];
	let at = 4;
	for (let k = 0, count = view.getUint32(0, true); k < count; k++) {
		if (at + 6 > bytes.length || bytes[at] !== 0x42 || bytes[at + 1] !== 0x4d) return [];
		const size = view.getUint32(at + 2, true);
		if (size < 6 || at + size > bytes.length) return [];
		all.push(bytes.subarray(at, at + size));
		at += size;
	}
	return all;
}

/** `landing` takes on the art in `bytes` (true), or keeps its plain look (false). */
export async function dress(landing, bytes) {
	const all = bitmaps(bytes);
	const take = async ([index, width, height]) => {
		if (!all[index]) return null;
		const picture = await createImageBitmap(new Blob([all[index]], { type: 'image/bmp' }));
		return picture.width === width && picture.height === height ? picture : null;
	};
	const [plate, button, hot] = await Promise.all([PLATE, BUTTON, HOT].map(take));
	if (!plate || !button || !hot) return false;

	const cut = (width, height, draw) => {
		const canvas = document.createElement('canvas');
		canvas.width = width;
		canvas.height = height;
		draw(canvas.getContext('2d'));
		return `url(${canvas.toDataURL()})`;
	};
	const part = (x, y, w, h) => cut(w, h, (g) => g.drawImage(plate, x, y, w, h, 0, 0, w, h));
	// the button without its letters: its ends and a column between them, cut to the pill (the
	// picture's dark backdrop would show as a box)
	const pill = (picture) =>
		cut(60, 30, (g) => {
			g.beginPath();
			g.roundRect(3, 3.5, 54, 23, 11.5);
			g.clip();
			g.drawImage(picture, 0, 0, 20, 30, 0, 0, 20, 30);
			g.drawImage(picture, 20, 0, 2, 30, 20, 0, 20, 30);
			g.drawImage(picture, 160, 0, 20, 30, 40, 0, 20, 30);
		});
	const art = {
		plate: part(120, 150, 200, 120),
		'left-top': part(0, 20, 60, 70),
		// (a length of bar between the screws: stretched, a screw became a smear)
		'left-bar': part(0, 110, 60, 90),
		'left-bottom': part(0, 240, 60, 70),
		'right-top': part(580, 20, 60, 70),
		'right-bar': part(580, 110, 60, 90),
		'right-bottom': part(580, 240, 60, 70),
		pill: pill(button),
		'pill-hot': pill(hot),
	};
	for (const [name, value] of Object.entries(art)) landing.style.setProperty(`--art-${name}`, value);
	landing.classList.add('art');
	return true;
}
