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

/** The game hides the mouse pointer (missions, videos) and shows it again (menus). */
export function cursor(hidden) {
	const canvas = document.getElementById('game');
	if (canvas) canvas.style.cursor = hidden ? 'none' : '';
}
