// What the page tells the Emupedia shell (wasm/shell, see createCanvasShell in its
// web/canvas-shell.js) about the game.

const ABOUT = `<section class="about-block" data-about="game">
	<h3>Future Cop: L.A.P.D.</h3>
	<p>A game published by Electronic Arts in 1998: you fight for Los Angeles in a police machine that walks or hovers.</p>
	<p>This page runs the native Rust port of the game, built for the browser. The saved games and settings stay in this browser.</p>
</section>`;

/** The options createCanvasShell takes. `canvas`: the game's; `glue`: the runtime; `sizer`:
 * the canvas's size (sizer.js). */
export function shellOptions({ canvas, glue, sizer }) {
	return {
		id: 'fcop',
		canvas,
		// Scale: the size the game draws at, down to the smallest it can
		picture: { size: sizer.ask, density: () => window.devicePixelRatio || 1, min: { width: 640, height: 480 }, renderer: 'WebGL 2' },
		aspect: true,
		capture: false, // (the game does not turn with the mouse)
		frames: () => glue.frames(),
		stage: { label: 'Future Cop', about: ABOUT },
		bar: {
			about: { label: 'About Future Cop', help: 'The game: what it is, who made it, and what this page runs.' },
		},
		// Escape reaches the game's menu in fullscreen, and Ctrl (the special weapon) with W, T or N
		// does not close the page or open a tab there
		fullscreenKeys: ['Escape', 'KeyW', 'KeyT', 'KeyN'],
	};
}
