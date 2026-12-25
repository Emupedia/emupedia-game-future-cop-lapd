// What the runtime tells the page. main.js says what to do with it.
let onExit = (code) => console.log(`the game ended (${code})`);

export function exited(code) {
	onExit(code);
}

export function whenExited(handler) {
	onExit = handler;
}
