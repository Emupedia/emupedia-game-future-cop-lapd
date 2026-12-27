// The canvas's backing size: the canvas's own, or the one the shell's Scale asks for, in screen
// pixels. `resize(width, height)` is the game's.
export function createSizer(canvas, resize) {
	let asked = null; // in CSS pixels, once the shell has asked
	const refresh = () => {
		const [width, height] = asked ?? [canvas.clientWidth, canvas.clientHeight];
		if (!width || !height) return; // (not shown yet)
		const scale = window.devicePixelRatio || 1;
		resize(Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale)));
	};
	return {
		ask(width, height) {
			asked = [width, height];
			refresh();
		},
		refresh,
	};
}
