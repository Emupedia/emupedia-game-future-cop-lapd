// The mouse over the game's canvas. Free, it is where the browser says. Captured (the bar's
// Capture mouse, or a click on a mission), the browser tells only its movements: the page keeps
// its place inside the canvas, draws a pointer there in the menus (the browser shows none), and
// in a mission tells the game the movement to the side, which turns the robot.

// the DOM's buttons (left, middle, right, back, forward) as the game's (left, right, middle, ...)
const BUTTONS = [0, 2, 1, 3, 4];

/**
 * canvas: the game's. game: the runtime (input_move, input_motion, input_button, shell_state).
 * cursor: { hidden(), movie(), whenChanged(handler) }, whether the game hides the pointer
 * (missions and movies) and word when that changes.
 */
export function mouse(canvas, game, cursor) {
	const doc = canvas.ownerDocument;
	const pointer = doc.createElement('div');
	pointer.id = 'mouse-pointer';
	pointer.hidden = true;
	let at; // the canvas's pixels
	let playing = false; // captured in a mission: given back when a menu opens
	const captured = () => doc.pointerLockElement === canvas;
	const within = (value, size) => Math.min(Math.max(value, 0), size - 1);
	const middle = () => [canvas.width / 2, canvas.height / 2];
	// "Use Mouse" (the game's Mouse screen, the bar's "Steer with"): on until switched off
	const used = () => JSON.parse(game.shell_state() || '{}').useMouse !== false;

	function draw() {
		pointer.hidden = !captured() || cursor.hidden();
		if (pointer.hidden) return;
		// (beside the canvas, in the shell's frame: the canvas may take only a part of it, at an
		// Aspect ratio with bars at its sides)
		if (pointer.parentElement !== canvas.parentElement) canvas.parentElement.append(pointer);
		pointer.style.left = `${canvas.offsetLeft + (within(at[0], canvas.width) / canvas.width) * canvas.offsetWidth}px`;
		pointer.style.top = `${canvas.offsetTop + (within(at[1], canvas.height) / canvas.height) * canvas.offsetHeight}px`;
	}
	// (and again when the canvas's size changes under a mouse that rests)
	new ResizeObserver(() => at && draw()).observe(canvas);

	/** Where the mouse is after `event`, told to the game. */
	function follow(event) {
		const box = canvas.getBoundingClientRect();
		const across = canvas.width / box.width;
		const down = canvas.height / box.height;
		if (captured()) {
			at ??= middle();
			at = [within(at[0] + event.movementX * across, canvas.width), within(at[1] + event.movementY * down, canvas.height)];
		} else at = [(event.clientX - box.left) * across, (event.clientY - box.top) * down];
		game.input_move(Math.round(at[0]), Math.round(at[1]));
		draw();
	}

	canvas.addEventListener('mousemove', (event) => {
		follow(event);
		// (in a mission only: moving a menu's pointer turns nothing)
		if (captured() && cursor.hidden()) game.input_motion(event.movementX);
	});
	canvas.addEventListener('mousedown', (event) => {
		event.preventDefault();
		follow(event);
		game.input_button(BUTTONS[event.button] ?? 0, true);
	});
	window.addEventListener('mouseup', (event) => {
		if (event.button > 2) event.preventDefault(); // (back and forward are the game's, not the browser's)
		game.input_button(BUTTONS[event.button] ?? 0, false);
	});
	// a click on a mission captures the mouse, as the game keeps it on a computer (the bar's
	// "Capture mouse on click", off, holds this back: the shell's capture.js)
	canvas.addEventListener('pointerdown', (event) => {
		if (event.pointerType !== 'mouse' || captured() || !cursor.hidden() || cursor.movie() || !used()) return;
		Promise.resolve(canvas.requestPointerLock()).catch(() => {}); // (refused just after one was left: the next click)
	});
	doc.addEventListener('pointerlockchange', () => {
		at ??= middle();
		playing = captured() && cursor.hidden();
		draw();
	});
	cursor.whenChanged(() => {
		if (playing && captured() && !cursor.hidden()) doc.exitPointerLock();
		draw();
	});
}
