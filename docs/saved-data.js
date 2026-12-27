// Saved Data, the shell's bar.data: the files the page keeps for the game (files.js), listed,
// exported and imported. Plain logic.

// the game's save slots, in save.cfg: 20 of 0x70 bytes from 0x28, the name first
const SLOTS = 20;
const FIRST = 0x28;
const SLOT = 0x70;
const NAME = 24;
const EMPTY = '-EMPTY-';

// what Export writes and Import takes, by name in any folder
const NAMES = ['save.cfg', 'autosave.cfg', 'registry.txt', 'controls.txt', 'gamepad.txt'];
const FOLDER = 'FCopLAPD/';
const MAX = 1048576; // (a file of the game is a few KB)

const base = (path) => path.slice(path.lastIndexOf('/') + 1).toLowerCase();

/** The names of the saved games in save.cfg's bytes. */
export function saveNames(bytes) {
	const names = [];
	for (let k = 0; k < SLOTS; k++) {
		const at = FIRST + k * SLOT;
		if (at + NAME > bytes.length) break;
		const raw = bytes.subarray(at, at + NAME);
		const end = raw.indexOf(0);
		const name = String.fromCharCode(...raw.subarray(0, end < 0 ? NAME : end));
		if (name && name !== EMPTY) names.push(name);
	}
	return names;
}

/** The saved games of the kept files (`files.kept()`). */
export const savedGames = (files) => {
	const save = files.kept().find(([path]) => base(path) === 'save.cfg');
	return save ? saveNames(save[1]) : [];
};

/** The shell's bar.data over `files`: kept(), put(path, bytes) and freeze() (files.js). */
export function createSavedData(files) {
	const importable = (name, path, size = 0) => NAMES.includes(name.toLowerCase()) && size <= MAX;
	return {
		accept: '.zip,.cfg,.txt,.json',
		available: () => true,
		files() {
			const list = files.kept().filter(([path]) => NAMES.includes(base(path))).map(([name, bytes]) => ({ name, bytes }));
			const missing = files.failures?.() ?? [];
			// (the shell says these after the download, or instead of it)
			if (missing.length) list.notes = [`This browser would not keep ${missing.map(base).join(', ')}: the export lacks it, or has an older one.`];
			return list;
		},
		importable,
		read(entries) {
			const parts = new Map();
			const unusable = [];
			for (const { name, path, bytes } of entries) {
				if (importable(name, path, bytes.length)) parts.set(FOLDER + name.toLowerCase(), bytes);
				else unusable.push(name);
			}
			const has = (name) => parts.get(FOLDER + name);
			const lines = [];
			if (has('save.cfg')) {
				const count = saveNames(has('save.cfg')).length;
				lines.push(`• the saved games (${count} saved ${count === 1 ? 'game' : 'games'})`);
			}
			if (has('autosave.cfg')) lines.push('• the progress kept after each mission');
			if (has('registry.txt')) lines.push("• the game's settings");
			if (has('controls.txt') || has('gamepad.txt')) lines.push('• the key bindings');
			return { lines, parts, unusable };
		},
		apply(parts) {
			const before = new Map(files.kept());
			const written = [];
			try {
				for (const [path, bytes] of parts) {
					files.put(path, bytes);
					written.push(path);
				}
			} catch (error) {
				// refused: what was there comes back, and the game goes on
				for (const path of written) {
					if (before.has(path)) files.put(path, before.get(path));
					else files.remove(path);
				}
				throw error;
			}
			// (the running game must not write its own back before the page restarts; none of its
			// threads runs between the writes above and here)
			files.freeze();
		},
	};
}
