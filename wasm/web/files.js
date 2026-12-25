// The page's side of the runtime's file reads (src/host/web/fs.rs): a data file is fetched when
// the game first opens it, and kept in the browser's cache under its size and time of change.
let memory;
let arrived;
let failed;
let cache; // Cache Storage, or what configure() gave
let changed = new Map(); // path -> when the server's file last changed
let fetcher = async (path) => {
	const response = await fetch(`data/${encoded(path)}`);
	if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`);
	return new Uint8Array(await response.arrayBuffer());
};

const encoded = (path) => path.split('/').map(encodeURIComponent).join('/');

/** memory, the runtime's `file_arrived` and `file_failed`, and the files' times of change; tests
 *  also give cache and fetcher. */
export function configure(options) {
	({ memory, arrived, failed, cache } = options);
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

export function request(id, pointer, length, size) {
	const path = new TextDecoder().decode(new Uint8Array(memory.buffer, pointer >>> 0, length).slice());
	load(path, size).then(
		(bytes) => arrived(id, bytes),
		(error) => {
			console.error(error);
			failed(id);
		},
	);
}
