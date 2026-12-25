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
