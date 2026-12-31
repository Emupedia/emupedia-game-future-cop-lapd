// The page: says what a browser lacks, loads the runtime, runs the game as the scheduler's first
// thread inside the Emupedia shell, and hands it the canvas, the input and the data files.
import { MANIFEST } from './data-root.js';
import { mouse } from './mouse.js';

const status = document.getElementById('status');
const canvas = document.getElementById('game');
const landing = document.getElementById('landing');
/** The landing page's screen says `text` ('busy', 'ready' for a click, or 'error'); nothing
 *  takes the page away from the game. */
const say = (text, state = 'busy') => {
	status.textContent = text;
	status.dataset.state = state;
	landing.hidden = !text;
};

/** The screen's pictures a second: from the middle one of the times between its next ones. */
function displayHz() {
	return new Promise((done) => {
		const times = [];
		const tick = (time) => {
			times.push(time);
			if (times.length <= 30) return requestAnimationFrame(tick);
			const gaps = times.slice(1).map((t, i) => t - times[i]).sort((a, b) => a - b);
			done(1000 / gaps[gaps.length >> 1]);
		};
		requestAnimationFrame(tick);
	});
}

/** The player's first click or key, let go of: from then on the browser lets sound out. */
function pressed() {
	return new Promise((done) => {
		const on = (event) => {
			if (event.key === 'Escape') return; // (the browser does not count it)
			window.removeEventListener('click', on);
			window.removeEventListener('keyup', on);
			done();
		};
		window.addEventListener('click', on);
		window.addEventListener('keyup', on);
	});
}

async function play() {
	const missing = [];
	if (!('Suspending' in WebAssembly)) missing.push('pausable WebAssembly (JSPI)');
	if (!document.createElement('canvas').getContext('webgl2')) missing.push('WebGL 2');
	if (missing.length) return say(`This browser cannot run the game: it lacks ${missing.join(' and ')}. Try a current Chrome or Edge.`, 'error');
	say('Loading the game…');
	// (only now: these need what was just checked)
	const [glue, { drive }, files, page, { createCanvasShell }, { shellOptions, followGame }] = await Promise.all([import('./fcop.js'), import('./sched.js'), import('./files.js'), import('./page.js'), import('./shell/canvas-shell.js'), import('./shell-config.js')]);
	const { createSizer } = await import('./sizer.js');
	const ex = await glue.default({ module_or_path: files.program(new URL('fcop_bg.wasm', import.meta.url).href) });
	const list = await fetch(MANIFEST, { cache: 'no-store' });
	if (!list.ok) throw new Error(`${MANIFEST}: HTTP ${list.status}`);
	const entries = await list.json();
	// (the game writes files only once it runs, when the shell below is made)
	files.configure({ memory: ex.memory, arrived: glue.file_arrived, failed: glue.file_failed, changed: new Map(entries.map(([path, , stamp]) => [path, stamp])), problem: (error) => shell.storageProblem(error) });
	glue.set_manifest(JSON.stringify(entries.map(([path, size]) => [path, size])));
	// the saves and settings of earlier visits, over what the server has
	for (const [path, bytes] of files.kept()) glue.file_kept(path, bytes);
	// (the picture kept once shown: the shell's effects, scalers and filler copy it)
	const graphics = canvas.getContext('webgl2', { alpha: false, antialias: false, preserveDrawingBuffer: true });
	// (the runtime's words to the page are read out of its memory, from set_canvas on)
	page.useMemory(ex.memory);
	// a shader the game cannot do without was not taken. The graphics going can be the cause, and
	// the card's side may know that some milliseconds before the page does: it is believed only
	// when they are still there a second later (as the shell does with its own; halt is below)
	let over = false;
	page.whenShaderRefused((why) =>
		setTimeout(() => {
			if (over || graphics.isContextLost()) return;
			console.error(why);
			halt('The game stopped', 'This browser’s graphics did not take one of the game’s shaders. Restart to try again: saved games and settings are kept.');
		}, 1000),
	);
	glue.set_canvas(canvas);
	// the browser lets sound out only after a click or a key
	for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, () => glue.resume_audio(), true);
	const scheduler = drive(ex);
	const sizer = createSizer(canvas, glue.resize);
	const shell = createCanvasShell(shellOptions({ canvas, glue, sizer, files, refresh: () => shell.bar.refresh() }));
	shell.sound.attach(page.sound());
	page.sound().setVolume(shell.sound.volume);
	page.sound().setMuted(shell.sound.muted);
	page.whenShown(glue.frame_shown);
	page.whenSound(glue.mix_audio);
	// Quit goes back to the landing page: the page is loaded anew (the game cannot be started again
	// in the same one, and what it saves is kept already), without asking about leaving. A game that
	// ended badly says so
	page.whenExited((code) => {
		scheduler.stop();
		shell.stop();
		if (code === 0) shell.core.reload();
		else shell.showEnd(`Game ended (exit code ${code})`, '');
	});
	// the game cannot go on: it stops here and says why, with Restart, which loads the page
	// afresh; what was saved stays
	function halt(title, text) {
		over = true;
		scheduler.stop();
		shell.stop();
		page.sound().setMuted(true);
		// (nothing over the message: a movie's player covered it; and a captured mouse could not
		// click Restart)
		page.movie_stop();
		document.exitPointerLock();
		shell.show();
		say('');
		shell.showEnd(title, text);
	}
	// a browser can take a page's graphics away (the computer slept, the graphics driver reset,
	// too many pages drawing in 3D) and the game cannot make them again: it stops before it draws
	// on what is gone
	canvas.addEventListener('webglcontextlost', () => halt('Graphics lost', 'The browser took the graphics away from this page, as it can after sleep or a graphics driver reset. Restart to play on: saved games and settings are kept.'));
	// the screen's rate is the game's where the player chose none. It is measured before the game
	// starts; a page out of sight shows no pictures, so then it comes when the page is seen
	const measured = displayHz().then(glue.set_display_hz);
	await Promise.race([measured, new Promise((done) => setTimeout(done, 1000))]);
	// (for the checks: only test builds have these)
	if (glue.smoke) window.fcop = { video: glue.video_shown, frames: glue.frames, dialog: glue.dialog_open, depth: glue.depth_buffer, passes: glue.passes, effect: glue.set_effect, highlights: glue.highlights, place: glue.place, bareSpots: glue.bare_spots, heal: glue.heal, audio: glue.audio_callbacks, peak: glue.audio_peak, blends: glue.animation_blends, level: page.volumeLevel, has: glue.dialog_has, render: glue.render_size, player: glue.player_position, heading: glue.player_heading, state: glue.game_state, swMode: glue.sw_mode, swCounts: glue.sw_counts, swWalks: glue.sw_walks, depthPoints: glue.depth_points, controlBox: glue.dialog_place, controlText: glue.dialog_text, waits: glue.frame_waits, dialogScale: glue.dialog_scale, crowded: glue.dialog_crowded, openMission: glue.open_mission, drawList: glue.draw_list, markDrawList: glue.mark_draw_list, endMission: glue.end_mission, leftShown: glue.picture_left_shown, shell };
	if (glue.smoke) window.fcop.settings = { state: glue.shell_state, volume: glue.shell_volume, frameRate: glue.shell_frame_rate, bind: glue.shell_bind, reset: glue.shell_reset_keys, vk: glue.shell_vk, mouseBind: glue.shell_mouse_bind };
	// the game opens with its movies, and the browser lets them be heard only after a click or
	// a key: it starts then. (Listening for the game's input only after that keeps the click
	// from skipping the first movie)
	if (over) return;
	say('Click to play', 'ready');
	await pressed();
	if (over) return;
	shell.show();
	shell.start();
	events(glue, scheduler, sizer, page.gameCursor);
	followGame(shell, glue);
	say('');
	await scheduler.run('start');
}

/** The canvas's size, the mouse, the keys, the focus and whether the page is in sight. */
function events(game, scheduler, sizer, cursor) {
	new ResizeObserver(sizer.refresh).observe(canvas);
	// (a move to a screen of another scale changes the pixels, not the size)
	window.addEventListener('resize', sizer.refresh);
	sizer.refresh();

	mouse(canvas, game, cursor);
	canvas.addEventListener('contextmenu', (event) => event.preventDefault());
	canvas.addEventListener(
		'wheel',
		(event) => {
			event.preventDefault();
			game.input_wheel(-Math.sign(event.deltaY) * Math.max(1, Math.round(Math.abs(event.deltaY) / 100)));
		},
		{ passive: false },
	);

	// the keys the browser keeps: reload, full screen, its tools. Ctrl+W, T and N go to the game
	// (Ctrl is its special weapon): the browser takes them itself where the page has no say
	const browsers = (event) => ['F5', 'F11', 'F12'].includes(event.code) || ((event.ctrlKey || event.metaKey) && ['KeyR', 'KeyL'].includes(event.code));
	// what a key types, as Windows sends it in WM_CHAR
	const TYPED = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27 };
	window.addEventListener('keydown', (event) => {
		if (browsers(event)) return;
		event.preventDefault();
		game.input_key(event.code, true, event.repeat);
		const typed = event.key.length === 1 && !event.ctrlKey && !event.metaKey ? event.key.charCodeAt(0) : TYPED[event.key];
		if (typed !== undefined && typed < 256) game.input_char(typed);
	});
	window.addEventListener('keyup', (event) => {
		if (!browsers(event)) event.preventDefault();
		// (every key let go reaches the game: one let go while Ctrl is held would stick)
		game.input_key(event.code, false, false);
	});

	window.addEventListener('focus', () => game.input_focus(true));
	window.addEventListener('blur', () => game.input_focus(false));
	document.addEventListener('visibilitychange', () => scheduler.hidden(document.hidden));
	if (document.hidden) scheduler.hidden(true);
}

play().catch((error) => {
	console.error(error);
	say(`The game stopped: ${error?.message ?? error}`, 'error');
});
