// What the page tells the Emupedia shell (wasm/shell, see createCanvasShell in its
// web/canvas-shell.js) about the game.

const ABOUT = `<section class="about-block" data-about="game">
	<h3>Future Cop: L.A.P.D.</h3>
	<p>A shooter made by EA Redwood Shores and published by Electronic Arts in 1998. You drive X1-Alpha, a police mech that walks or hovers, against the gangs that hold Los Angeles.</p>
	<p>This page runs the native Rust port of the game, built for the browser. The saved games and settings stay in this browser.</p>
</section>`;

/** The options createCanvasShell takes. `canvas`: the game's. */
export function shellOptions({ canvas }) {
	return {
		id: 'fcop',
		canvas,
		stage: { label: 'Future Cop', about: ABOUT },
		bar: {
			about: { label: 'About Future Cop', help: 'The game: what it is, who made it, and what this page runs.' },
		},
		// Escape reaches the game's menu in fullscreen, and Ctrl (the special weapon) with W, T or N
		// does not close the page or open a tab there
		fullscreenKeys: ['Escape', 'KeyW', 'KeyT', 'KeyN'],
	};
}
