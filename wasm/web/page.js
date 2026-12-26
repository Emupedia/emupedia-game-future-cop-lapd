// What the runtime asks of the page. main.js says what to do with it.
let onExit = (code) => console.log(`the game ended (${code})`);
let shown = () => {};

export function exited(code) {
	onExit(code);
}

export function whenExited(handler) {
	onExit = handler;
}

/** The runtime wants to know when the browser has shown what it drew. */
export function request_frame() {
	requestAnimationFrame(() => shown());
}

export function whenShown(handler) {
	shown = handler;
}

// A movie's H.264 copy (`dshow`): the browser's own player over the game's picture. Clicks pass
// through to the game, which skips the movie at one.
let memory;
let movie = null;
let failed = false;
let held = false;

export function useMemory(m) {
	memory = m;
}

export function movie_play(pointer, length, volume) {
	movie_stop();
	const path = new TextDecoder().decode(new Uint8Array(memory.buffer, pointer >>> 0, length).slice());
	failed = held = false;
	movie = document.createElement('video');
	movie.id = 'movie';
	movie.playsInline = true;
	movie.volume = volume;
	movie.onerror = () => (failed = true);
	movie.src = `data/${path.split('/').map(encodeURIComponent).join('/')}`;
	// over the game's picture in the shell's frame, under its bar
	const game = document.getElementById('game');
	if (game?.parentElement?.classList.contains('frame')) game.after(movie);
	else document.body.append(movie);
	resume();
}

/** 0 playing, 1 at its end, 2 it cannot be played. */
export function movie_state() {
	if (failed || !movie) return 2;
	return movie.ended ? 1 : 0;
}

export function movie_pause(on) {
	held = !!on;
	if (held) movie?.pause();
	else resume();
}

export function movie_volume(volume) {
	if (movie) movie.volume = volume;
}

export function movie_stop() {
	movie?.pause();
	movie?.remove();
	movie = null;
}

function resume() {
	if (!movie || held || document.hidden) return;
	const playing = movie;
	playing.play().catch((error) => {
		// (stopped or paused before it began: not a failure)
		if (error.name === 'AbortError' || playing !== movie) return;
		console.warn(error);
		failed = true;
	});
}

// (a page out of sight is silent)
globalThis.document?.addEventListener('visibilitychange', () => (document.hidden ? movie?.pause() : resume()));

// The game's sound: buffers of its mixer's output, one after another, two ahead of the audio
// clock. A buffer that is late (the page was busy) starts from now, never over the one before.
const FRAMES = 2048;
let audio;
let mix;
let next = 0;
let playing = false;

export function whenSound(handler) {
	mix = handler;
}

/** The output's samples a second, 0 if the browser gives none. */
export function audio_open() {
	try {
		audio = new AudioContext();
	} catch (error) {
		console.warn(`no sound: ${error.message}`);
		return 0;
	}
	audio.onstatechange = begin;
	// (running at once after a click: the game is asked for sound after this call, not inside it)
	setTimeout(begin);
	return audio.sampleRate;
}

/** The player clicked or pressed a key: the browser lets sound out now. */
export function audio_resume() {
	audio?.resume().then(begin);
}

function begin() {
	if (playing || audio.state !== 'running') return;
	playing = true;
	// two buffers, each giving the next when it has played
	queue();
	queue();
}

function queue() {
	const samples = mix(FRAMES); // left, right, left, ...
	const buffer = audio.createBuffer(2, FRAMES, audio.sampleRate);
	for (let side = 0; side < 2; side++) {
		const out = buffer.getChannelData(side);
		for (let i = 0; i < FRAMES; i++) out[i] = samples[2 * i + side];
	}
	const source = audio.createBufferSource();
	source.buffer = buffer;
	source.connect(audio.destination);
	source.onended = queue;
	next = Math.max(next, audio.currentTime + 0.005);
	source.start(next);
	next += buffer.duration;
}

/** The game hides the mouse pointer (missions, videos) and shows it again (menus). */
export function cursor(hidden) {
	const canvas = document.getElementById('game');
	if (canvas) canvas.style.cursor = hidden ? 'none' : '';
}
