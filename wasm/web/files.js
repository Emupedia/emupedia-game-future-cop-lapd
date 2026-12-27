// The page's side of the runtime's files (src/host/web/fs.rs): a data file is fetched when the
// game first reads it, and kept in the browser's cache under its size and time of change. What
// the game writes (saves, settings) is kept in the browser's storage, for the next visit. The
// program itself is kept as the data files are.
import { DATA_ROOT } from './data-root.js';

let memory;
let arrived;
let failed;
let cache; // Cache Storage, or what configure() gave
let storage; // localStorage, or what configure() gave
let problem; // told when the browser refuses to keep a file
const failed_to_keep = new Set(); // the files it last refused
const KEPT = 'fcop-file:'; // (the origin's storage is shared with its other pages)
let changed = new Map(); // path -> when the server's file last changed
let fetcher = async (path) => {
	const response = await fetch(`${DATA_ROOT}${encoded(path)}`);
	if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`);
	return new Uint8Array(await response.arrayBuffer());
};

const encoded = (path) => path.split('/').map(encodeURIComponent).join('/');

/** memory, the runtime's `file_arrived` and `file_failed`, and the files' times of change; tests
 *  also give cache, fetcher and storage. problem(error): the browser would not keep a file. */
export function configure(options) {
	({ memory, arrived, failed, cache, storage, problem } = options);
	changed = options.changed ?? changed;
	fetcher = options.fetcher ?? fetcher;
}

async function store() {
	if (cache === undefined) cache = globalThis.caches ? await caches.open('fcop-data-v1') : null;
	return cache;
}

/** The data file `path` of `size` bytes: from the cache, else fetched and kept. */
export async function load(path, size, stamp = changed.get(path) ?? 0) {
	// (the size alone misses a settings file rewritten at the same length)
	const key = `data/${encoded(path)}?size=${size}&changed=${stamp}`;
	const kept = await store();
	const hit = await kept?.match(key);
	if (hit) return new Uint8Array(await hit.arrayBuffer());
	const bytes = await fetcher(path);
	// (a full or refused cache only means fetching again next time)
	await kept?.put(key, new Response(bytes)).catch((error) => console.warn(error));
	return bytes;
}

const PROGRAM = 'fcop-program-v1';
/** The program just fetched being kept, and any before it let go. */
export let programKept = Promise.resolve();

/** The program at `address` (a build's own folder: what is there never changes): from the
 *  browser's keeping, else fetched and kept in place of any earlier build's. The ordinary web
 *  cache is not enough: the site lets it keep a file ten minutes. */
export async function program(address, { store = globalThis.caches, from = fetch } = {}) {
	// (a browser that keeps nothing for this page refuses the opening)
	const shelf = await store?.open(PROGRAM).catch(() => undefined);
	const hit = await shelf?.match(address);
	if (hit) return hit;
	const response = await from(address);
	// (kept while the caller compiles it as it arrives)
	if (shelf && response.ok) {
		programKept = shelf
			.put(address, response.clone())
			.then(async () => {
				for (const old of await shelf.keys()) if (old.url !== address) await shelf.delete(old);
			})
			.catch((error) => console.warn(error));
	}
	return response;
}

// (a browser that keeps nothing for this page refuses even the look)
function kept_in() {
	try {
		return storage ?? globalThis.localStorage;
	} catch (error) {
		console.warn(`saves and settings are not kept: ${error.message}`);
		return undefined;
	}
}

const text = (pointer, length) => new TextDecoder().decode(new Uint8Array(memory.buffer, pointer >>> 0, length).slice());

function base64(bytes) {
	let binary = '';
	for (let at = 0; at < bytes.length; at += 0x8000) binary += String.fromCharCode.apply(null, bytes.subarray(at, at + 0x8000));
	return btoa(binary);
}

// after an import or Forget, what the running game writes is not kept
let frozen = false;
export function freeze() {
	frozen = true;
}

/** Keep `bytes` as the file `path`; throws when the browser refuses. */
export function put(path, bytes) {
	const to = kept_in();
	if (!to) throw new Error('this browser keeps nothing for this page');
	to.setItem(KEPT + path, base64(bytes));
}

export function remove(path) {
	kept_in()?.removeItem(KEPT + path);
}

/** The files the game wrote that the browser would not keep. */
export const failures = () => [...failed_to_keep];

/** Every kept file removed. */
export function clear() {
	const from = kept_in();
	const keys = [];
	for (let i = 0; i < (from?.length ?? 0); i++) if (from.key(i).startsWith(KEPT)) keys.push(from.key(i));
	for (const key of keys) from.removeItem(key);
}

/** The game wrote the file at `path`: it is stored, as base64. */
export function keep(path, length, data, size) {
	if (frozen) return;
	const name = text(path, length);
	try {
		put(name, new Uint8Array(memory.buffer, data >>> 0, size));
		failed_to_keep.delete(name);
	} catch (error) {
		console.warn(`${name} is not kept: ${error.message}`);
		failed_to_keep.add(name);
		problem?.(error);
	}
}

export function forget(path, length) {
	if (!frozen) kept_in()?.removeItem(KEPT + text(path, length));
}

/** The files kept from earlier visits, as [path, bytes]. */
export function kept() {
	const from = kept_in();
	const files = [];
	for (let i = 0; i < (from?.length ?? 0); i++) {
		const key = from.key(i);
		if (key.startsWith(KEPT)) files.push([key.slice(KEPT.length), Uint8Array.from(atob(from.getItem(key)), (c) => c.charCodeAt(0))]);
	}
	return files;
}

export function request(id, pointer, length, size) {
	const path = text(pointer, length);
	load(path, size).then(
		(bytes) => arrived(id, bytes),
		(error) => {
			console.error(error);
			failed(id);
		},
	);
}
