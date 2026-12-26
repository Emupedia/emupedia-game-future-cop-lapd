// What the page tells the Emupedia shell (wasm/shell, see createCanvasShell in its
// web/canvas-shell.js) about the game.

import { createSavedData, savedGames } from './saved-data.js';

const SHELL_ID = 'fcop';
const GAME_HELP = 'The saved games and settings: export them to a ZIP file, bring them back in another browser, or forget them.';
const SAVED_HELP = 'The games saved in this browser, exporting and importing them with the settings and keys, and deleting everything the browser keeps for the game. The downloaded game files stay.';
const ASK_LEAVE = 'On (the default): while the game runs, closing or reloading the page (Ctrl+W, F5, the cross of the tab) makes the browser ask first, so one wrong key does not lose the mission you are in; and where the browser lets a page stop it (in fullscreen), Ctrl+W, Ctrl+T and Ctrl+N reach the game. Off: the page closes at once.';
const FORGET = 'Forget everything this browser keeps for Future Cop?\n\nIt deletes your saved games, settings and keys, and what this page remembers (its volume, its choices). The downloaded game files stay.\n\nThis cannot be undone.';

/** Forget data: the kept files and the shell's choices. */
async function forgetEverything(files) {
	files.freeze();
	files.clear();
	try {
		const ours = [];
		for (let i = 0; i < localStorage.length; i++) if (localStorage.key(i).startsWith(`${SHELL_ID}.`)) ours.push(localStorage.key(i));
		for (const key of ours) localStorage.removeItem(key);
	} catch {
		// storage the browser blocks has nothing to forget
	}
	await new Promise((resolve) => {
		const request = indexedDB.deleteDatabase(`${SHELL_ID}-wasm`);
		request.onsuccess = request.onerror = request.onblocked = () => resolve();
	});
}

const ABOUT = `<section class="about-block" data-about="game">
	<h3>Future Cop: L.A.P.D.</h3>
	<p>A game published by Electronic Arts in 1998: you fight for Los Angeles in a police machine that walks or hovers.</p>
	<p>This page runs the native Rust port of the game, built for the browser. The saved games and settings stay in this browser.</p>
</section>`;

/** The options createCanvasShell takes. `canvas`: the game's; `glue`: the runtime; `sizer`:
 * the canvas's size (sizer.js); `files`: the kept files (files.js). */
export function shellOptions({ canvas, glue, sizer, files }) {
	return {
		id: SHELL_ID,
		canvas,
		// Scale: the size the game draws at, down to the smallest it can
		picture: { size: sizer.ask, density: () => window.devicePixelRatio || 1, min: { width: 640, height: 480 }, renderer: 'WebGL 2' },
		aspect: true,
		capture: false, // (the game does not turn with the mouse)
		frames: () => glue.frames(),
		stage: { label: 'Future Cop', about: ABOUT },
		bar: {
			about: { label: 'About Future Cop', help: 'The game: what it is, who made it, and what this page runs.' },
			texts: { askLeave: ASK_LEAVE },
			data: createSavedData(files),
			menu: {
				// the Game section: Saved Data, which says how many games are saved and opens them,
				// with Export data, Import data and Forget data
				game: {
					value: () => '',
					help: GAME_HELP,
					rows: (d, ui) => {
						const count = savedGames(files).length;
						d.push(ui.goRow('Saved Data', 'saved', count ? `${count} saved ${count === 1 ? 'game' : 'games'}` : 'no saved games', SAVED_HELP));
						return d;
					},
				},
				views: {
					saved: (d, ui) => {
						d.push({ kind: 'grp', label: 'Saved games' });
						const names = savedGames(files);
						if (!names.length) d.push({ kind: 'note', info: true, label: "No saved games yet: the menu's SAVE GAME makes one." });
						for (const name of names) d.push({ kind: 'info', label: name, value: '', help: `"${name}": a game saved with the menu's SAVE GAME; LOAD GAME brings it back.` });
						return ui.dataRows(d);
					},
				},
			},
		},
		forget: { confirm: FORGET, clear: () => forgetEverything(files) },
		// Escape reaches the game's menu in fullscreen, and Ctrl (the special weapon) with W, T or N
		// does not close the page or open a tab there
		fullscreenKeys: ['Escape', 'KeyW', 'KeyT', 'KeyN'],
	};
}
