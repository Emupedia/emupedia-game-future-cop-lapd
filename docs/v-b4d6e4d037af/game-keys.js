// The shell's "Redefine keyboard keys" and "Redefine mouse buttons" (see wasm/shell/web/gamekeys.js)
// over the game's bindings (platform::shell): the keyboard key of each action, both players', by
// its Windows virtual key, and beside them the action of each mouse button. Plain logic.

// the game's actions, in the order of its tables: id, name, group
const ACTIONS = [
	['forward', 'Move forward', 'Movement'],
	['back', 'Move back', 'Movement'],
	['turn-right', 'Turn right', 'Movement'],
	['turn-left', 'Turn left', 'Movement'],
	['gun', 'Fire gun', 'Weapons'],
	['action', 'Action', 'Other'],
	['special', 'Special weapon', 'Weapons'],
	['jump', 'Jump', 'Movement'],
	['map', 'Map', 'Other'],
	['camera', 'Camera', 'Other'],
	['jink-left', 'Jink left', 'Movement'],
	['jink-right', 'Jink right', 'Movement'],
	['heavy', 'Heavy weapon', 'Weapons'],
	['target', 'Change target', 'Weapons'],
	['transform', 'Transform', 'Other'],
];
const GROUPS = ['Movement', 'Weapons', 'Other'];

// the keys the game has (src/platform/window_web.rs), by KeyboardEvent.code; a virtual key that two
// share is named after the first
const CODES = [
	...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').map((l) => `Key${l}`),
	...Array.from({ length: 10 }, (_, n) => `Digit${n}`),
	...Array.from({ length: 10 }, (_, n) => `Numpad${n}`),
	...Array.from({ length: 12 }, (_, n) => `F${n + 1}`),
	...'Escape Enter NumpadEnter Space Tab Backspace ShiftLeft ShiftRight ControlLeft ControlRight AltLeft AltRight ArrowLeft ArrowUp ArrowRight ArrowDown Insert Delete Home End PageUp PageDown NumpadAdd NumpadSubtract NumpadMultiply NumpadDivide NumpadDecimal Minus Equal Comma Period Slash Semicolon Quote BracketLeft BracketRight Backslash Backquote Pause'.split(' '),
];
const NAMES = {
	Escape: 'Esc', ShiftLeft: 'Shift', ControlLeft: 'Ctrl', AltLeft: 'Alt', PageUp: 'Page Up', PageDown: 'Page Down',
	ArrowUp: 'Up arrow', ArrowDown: 'Down arrow', ArrowLeft: 'Left arrow', ArrowRight: 'Right arrow',
	NumpadAdd: 'Numpad +', NumpadSubtract: 'Numpad -', NumpadMultiply: 'Numpad *', NumpadDivide: 'Numpad /', NumpadDecimal: 'Numpad .',
	Minus: '-', Equal: '=', Comma: ',', Period: '.', Slash: '/', Semicolon: ';', Quote: "'", BracketLeft: '[', BracketRight: ']', Backslash: '\\', Backquote: '`',
};
const nameOf = (code) => NAMES[code] ?? code.replace(/^Key|^Digit/, '').replace(/^Numpad(\d)$/, 'Numpad $1');

// the mouse's buttons by their virtual keys, in the game's order of them (platform::mouse)
const MOUSE = [
	{ key: '1', label: 'Left button', paints: 'left' },
	{ key: '2', label: 'Right button', paints: 'right' },
	{ key: '4', label: 'Middle button', paints: 'middle' },
	{ key: '5', label: 'Back button' },
	{ key: '6', label: 'Forward button' },
];

const actions = ['p1', 'p2'].flatMap((player, p) =>
	GROUPS.flatMap((group) =>
		ACTIONS.map(([id, label, g], a) => g === group && { id: `${player}.${id}`, label, group: p ? `Player 2: ${group}` : group, at: [p, a] }).filter(Boolean),
	),
);
const actionAt = new Map(actions.map((a) => [a.at.join(), a.id]));
const placeOf = new Map(actions.map((a) => [a.id, a.at]));

const buttonOf = (key) => MOUSE.findIndex((b) => b.key === String(key));

/** The keys provider over `state()` (`{keys: [[vk, ...], [...]], mouse: [player * 15 + action or
 * -1, ...]}`, null before the game starts), `bind(player, action, vk)` (0: none),
 * `bindMouse(button, player * 15 + action or -1)`, `reset()` and `vk(code)` (0: no such key). */
export function createGameKeys({ state, bind, bindMouse, reset, vk }) {
	let codes; // virtual key -> code, made once the runtime answers
	let moved = null; // the key an action had before the one just bound to it
	const codeOf = (key) => {
		if (!codes) {
			codes = new Map();
			for (const code of CODES) {
				const v = vk(code);
				if (v && !codes.has(v)) codes.set(v, code);
			}
		}
		return codes.get(Number(key)) ?? '';
	};
	const read = () => {
		const out = {};
		const now = state();
		now?.keys.forEach((player, p) =>
			player.forEach((key, a) => {
				// (a mouse button bound as an older key: the buttons' own list says what they do)
				if (key && buttonOf(key) < 0 && !(String(key) in out)) out[String(key)] = actionAt.get([p, a].join());
			}),
		);
		now?.mouse.forEach((at, button) => {
			const action = at >= 0 && actionAt.get([Math.floor(at / 15), at % 15].join());
			if (action) out[MOUSE[button].key] = action;
		});
		return out;
	};
	return {
		actions: actions.map(({ id, label, group }) => ({ id, label, group })),
		slots: 1, // (the game keeps one key for each action)
		live: true,
		mouse: { buttons: MOUSE },
		available: () => state() !== null,
		fromEvent(event) {
			if (event.code === 'Escape') return { refused: "Escape opens the game's menu." };
			const key = vk(event.code);
			return key ? { key: String(key) } : { refused: 'The game has no such key.' };
		},
		label: (key) => MOUSE.find((b) => b.key === String(key))?.label ?? (codeOf(key) ? nameOf(codeOf(key)) : `Key ${key}`),
		code: (key) => (MOUSE.some((b) => b.key === String(key)) ? '' : codeOf(key)),
		read,
		bind(key, id) {
			const button = buttonOf(key);
			if (button >= 0) {
				const place = id && placeOf.get(id);
				bindMouse(button, place ? place[0] * 15 + place[1] : -1);
				return;
			}
			// the shell binds the new key first and frees the old one after it: the game has
			// freed it then, and it may still be another action's
			if (!id && key === moved) {
				moved = null;
				return;
			}
			moved = null;
			const to = id ?? read()[key];
			const place = to && placeOf.get(to);
			if (!place) return;
			if (id) {
				const before = String(state()?.keys[place[0]][place[1]] ?? 0);
				if (read()[before] === id) moved = before;
			}
			bind(place[0], place[1], id ? Number(key) : 0);
		},
		reset: () => reset(),
	};
}
