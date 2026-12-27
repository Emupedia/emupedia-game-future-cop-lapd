// What the page tells the Emupedia shell (wasm/shell, see createCanvasShell in its
// web/canvas-shell.js) about the game.

import { createGameKeys } from './game-keys.js';
import { createSavedData, savedGames } from './saved-data.js';

const SHELL_ID = 'fcop';
const GAME_HELP = 'The saved games and settings: export them to a ZIP file, bring them back in another browser, or forget them.';
const SAVED_HELP = 'The games saved in this browser, exporting and importing them with the settings and keys, and deleting everything the browser keeps for the game. The downloaded game files stay.';
const ASK_LEAVE = 'On (the default): while the game runs, closing or reloading the page (Ctrl+W, F5, the cross of the tab) makes the browser ask first, so one wrong key does not lose the mission you are in; and where the browser lets a page stop it (in fullscreen), Ctrl+W, Ctrl+T and Ctrl+N reach the game. Off: the page closes at once.';
const FORGET = 'Forget everything this browser keeps for Future Cop?\n\nIt deletes your saved games, settings and keys, and what this page remembers (its volume, its choices). The downloaded game files stay.\n\nThis cannot be undone.';

// the running game's settings (platform::shell), null until it has started
const gameState = (glue) => {
	const s = glue.shell_state();
	return s ? JSON.parse(s) : null;
};

// the game's volumes, its 0...127 as the bar's 0...100: the index is the game's (effects, music,
// movies)
const percent = (value) => Math.round((value * 100) / 127);
const VOLUMES = [
	['music', 'Music', 1, "How loud the music is: the game's Audio screen has the same slider."],
	['sfx', 'Sound FX', 0, "How loud the sound effects are: the game's Audio screen has the same slider."],
	['movies', 'Movies', 2, "How loud the movies are: the game's Audio screen has the same slider."],
];
const volumes = (glue) =>
	VOLUMES.map(([id, label, which, help]) => ({
		id,
		label,
		help,
		dflt: 50,
		get: () => {
			const s = gameState(glue);
			return s ? percent(s.volumes[which]) : null;
		},
		set: (value) => glue.shell_volume(which, Math.round((value * 127) / 100)),
	}));

// the game's frame rates (Preferences has them; unlimited is left out: a page shows no more than
// the screen does), and the screen's
const FRAME_RATES = [
	{ value: '0', label: 'Original (37.5)', help: "The game's own 37.5 pictures a second." },
	...[60, 75, 100, 120, 144, 165, 240, 300].map((fps) => ({ value: String(fps), label: `${fps} fps`, help: `${fps} pictures a second, drawn between the game's own steps; no more than your screen shows.` })),
	{ value: 'display', label: 'Display rate', display: true, help: "Your screen's rate (the highest of the game's rates up to it). The default." },
];
const frameRate = (glue) => ({
	choices: FRAME_RATES,
	dflt: 'display',
	set: (value) => glue.shell_frame_rate(value === 'display' ? undefined : Number(value)),
});

// whether a mission uses the mouse, as the other ports' "Steer with" (the game's Mouse screen has
// it as "Use Mouse"); a change is made at once, no restart (data-game)
const STEER = `<label class="pick" title="How you play a mission: with the mouse beside the keys (it turns you, and its buttons do actions), or with the keys alone. A change is made at once. The game's Preferences has it too (Mouse, Use Mouse).">
	<span>Steer with</span>
	<select id="control" aria-label="Steer with" data-game="1">
		<option value="0" data-help="The keyboard alone: the mouse neither turns you nor does an action in a mission. The menus keep it.">Keyboard</option>
		<option value="1" data-help="The mouse beside the keys: moving it turns you, and its buttons do what is set under Redefine mouse buttons. The default.">Mouse</option>
	</select>
</label>`;

/** "Steer with" told to the game as it is chosen. */
function offerSteering(glue) {
	const select = document.getElementById('control');
	select?.addEventListener('change', () => glue.shell_use_mouse(select.value === '1'));
}

// what draws the game: the shell shows a fixed name, this game has two (the game's own numbers)
const RENDERERS = [
	{ value: 'software', number: 0, label: 'Software', help: "The game's own renderer, as in 1998: drawn by the processor at the game's resolution." },
	{ value: 'webgl', number: 1, label: 'WebGL 2', help: "The game's 3D renderer on the graphics card: sharp at any size, widescreen and the new effects. The default." },
];

/** The shell's Renderer row, made a choice. It takes over in the main menu, as Preferences'. */
function offerRenderers(glue) {
	const select = document.getElementById('renderer');
	if (!select) return;
	select.replaceChildren(
		...RENDERERS.map(({ value, label, help }) => {
			const option = new Option(label, value);
			option.dataset.help = help;
			return option;
		}),
	);
	select.disabled = false;
	delete select.dataset.readonly;
	const label = select.closest('label');
	if (label) label.title = 'What draws the game. It takes over in the main menu: a mission keeps the renderer it began with. Preferences has it too.';
	select.addEventListener('change', () => glue.shell_renderer(RENDERERS.find((r) => r.value === select.value).number));
}

/** The shell's Frame rate choice kept equal to the game's, which is the truth (it can be changed in
 * Preferences too). Once the game has started, its choices are given to it (Scale among them). */
export function followGame(shell, glue) {
	let applied = false;
	setInterval(() => {
		const s = gameState(glue);
		if (!s) return;
		const rate = s.frameRate === null ? 'display' : String(s.frameRate);
		if (!applied) {
			shell.prefs.set('framerate', rate);
			shell.picture.apply();
			offerRenderers(glue);
			offerSteering(glue);
			applied = true;
		}
		const control = document.getElementById('control');
		const steering = s.useMouse ? '1' : '0';
		if (control && control.value !== steering) {
			control.value = steering;
			control.dispatchEvent(new Event('refresh', { bubbles: true }));
		}
		const renderer = document.getElementById('renderer');
		const drawing = RENDERERS[s.renderer].value;
		if (renderer && renderer.value !== drawing) {
			renderer.value = drawing;
			renderer.dispatchEvent(new Event('refresh', { bubbles: true }));
		}
		const select = document.getElementById('smooth');
		if (select && select.value !== rate) {
			shell.prefs.set('framerate', rate);
			select.value = rate;
			select.dispatchEvent(new Event('refresh', { bubbles: true }));
		}
	}, 500);
}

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
	<img class="about-logo" src="logo.png" width="88" height="88" alt="Future Cop: L.A.P.D.">
	<h3>Future Cop: L.A.P.D.</h3>
	<p>A game published by Electronic Arts in 1998: you fight for Los Angeles in a police machine that walks or hovers.</p>
	<p>This page runs the native Rust port of the game, built for the browser. The saved games and settings stay in this browser.</p>
</section>`;

// How to play, besides what the shell draws from the bindings
// how far the mouse turns the robot: the bar's row in Controls, Mouse controls, as Preferences'
// "Mouse Turning" has it
const mouseRows = (glue) => (d) => {
	const s = gameState(glue);
	if (!s) return;
	d.push({ kind: 'range', label: 'Mouse turning', min: 0, max: 300, step: 25, get: () => gameState(glue)?.mouseTurn ?? s.mouseTurn, set: (value) => glue.shell_mouse_turn(value), fmt: (v) => (Number(v) ? `${v}%` : 'Off'), help: "How far a mission turns you as the captured mouse moves to the side; Off leaves turning to the keys. The game's Preferences has it too (Mouse, Mouse Turning)." });
};

const howToMore = (kit) =>
	`<section class="how-sec"><h3>The game</h3><ul class="how-keys">${kit.row(kit.capCode('Escape', 'Esc'), 'The pause menu in a mission')}${kit.row(kit.capCode('Space', 'Space'), 'Skips a movie; so does a click')}</ul><p class="how-note">The menus are used with the mouse. In a mission a click captures it: moving it turns you, and its buttons can be given to actions (the game's Keyboard screen).</p></section>`;

/** The options createCanvasShell takes. `canvas`: the game's; `glue`: the runtime; `sizer`:
 * the canvas's size (sizer.js); `files`: the kept files (files.js); `refresh()`: draws the
 * settings panel again. */
export function shellOptions({ canvas, glue, sizer, files, refresh }) {
	return {
		id: SHELL_ID,
		canvas,
		// Scale: the size the game draws at, down to the smallest it can
		picture: { size: sizer.ask, density: () => window.devicePixelRatio || 1, min: { width: 640, height: 480 }, renderer: 'WebGL 2', frameRate: frameRate(glue) },
		keys: createGameKeys({
			state: () => gameState(glue),
			bind: (player, action, key) => glue.shell_bind(player, action, key),
			bindMouse: (button, action) => glue.shell_mouse_bind(button, action),
			// (the game takes its default keys at its next message pump: the panel then)
			reset: () => {
				glue.shell_reset_keys();
				setTimeout(refresh, 300);
			},
			vk: (code) => glue.shell_vk(code),
		}),
		volumes: volumes(glue),
		volumesWatch: 500, // (the game's Audio screen moves them too)
		aspect: true,
		capture: true, // (Capture mouse: the page keeps its own pointer while the browser holds the mouse, mouse.js)
		frames: () => glue.frames(),
		stage: { label: 'Future Cop', about: ABOUT, model: STEER },
		bar: {
			about: { label: 'About Future Cop', help: 'The game: what it is, who made it, and what this page runs.' },
			texts: { askLeave: ASK_LEAVE },
			data: createSavedData(files),
			menu: {
				howTo: { more: howToMore },
				mouse: { rows: mouseRows(glue) },
				// (icons the shell has, for the rows the game adds: the About row's is the Game section's too)
				icons: { Music: 'note', 'Sound FX': 'sparkles', Movies: 'video', 'Mouse turning': 'capture', 'About Future Cop': 'shield' },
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
