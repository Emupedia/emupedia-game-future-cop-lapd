// The game's files in the browser:
//   node --experimental-wasm-jspi wasm/test/files.mjs     (after: node wasm/build.mjs --test)
// Made-up files served from memory: no game data.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const site = new URL('../build/site/', import.meta.url);
const glue = await import(new URL('fcop.js', site));
const { drive } = await import(new URL('sched.js', site));
const files = await import(new URL('files.js', site));
const ex = await glue.default({ module_or_path: await readFile(new URL('fcop_bg.wasm', site)) });
const scheduler = drive(ex);
const limit = setTimeout(() => {
	console.error('files: nothing finished in 20 s');
	process.exit(1);
}, 20_000);

const bytes = (text) => new TextEncoder().encode(text);
const server = new Map([
	['FCopLAPD/febmp.bin', bytes('x')],
	['FCopLAPD/Missions/M2C', bytes('hello')],
	['FCopLAPD/Missions/M3A', bytes('b')],
]);
const kept = new Map();
const cache = {
	match: async (key) => (kept.has(key) ? new Response(kept.get(key)) : undefined),
	put: async (key, response) => {
		kept.set(key, await response.arrayBuffer());
	},
};
const fetched = [];
const fetcher = async (path) => {
	fetched.push(path);
	if (!server.has(path)) throw new Error(`${path}: the made-up server does not have it`);
	return server.get(path);
};
// (the browser's localStorage)
const stored = new Map();
const storage = {
	get length() {
		return stored.size;
	},
	key: (i) => [...stored.keys()][i] ?? null,
	getItem: (key) => stored.get(key) ?? null,
	setItem: (key, value) => stored.set(key, String(value)),
	removeItem: (key) => stored.delete(key),
};
files.configure({ memory: ex.memory, arrived: glue.file_arrived, failed: glue.file_failed, cache, fetcher, storage });

// a list without what the game needs is refused, and says what is missing
assert.throws(() => glue.set_manifest('[["FCopLAPD/Missions/M2C",5]]'), /febmp\.bin/);
assert.throws(() => glue.set_manifest('[["FCopLAPD/febmp.bin",1]]'), /Missions/);
// (GONE is listed, but the server does not have it)
const manifest = [...server].map(([path, data]) => [path, data.length]).concat([['FCopLAPD/Missions/GONE', 3]]);
glue.set_manifest(JSON.stringify(manifest));

const error = console.error;
console.error = () => {}; // the failed fetch is reported there
await scheduler.run('selftest_files');
console.error = error;
assert.equal(glue.selftest_files_result(), 'read hello; listed GONE M2C M3A; unread 1; missing no; gone no; written back yes');
assert.deepEqual(fetched, ['FCopLAPD/Missions/M2C', 'FCopLAPD/Missions/GONE'], 'only what was read is fetched');

// what the game wrote, and nothing else, is kept for the next visit
const kept_now = () => Object.fromEntries(files.kept().map(([path, data]) => [path, [...data]]));
assert.deepEqual(kept_now(), { 'FCopLAPD/registry.txt': [...bytes('a=1')], 'FCopLAPD/autosave.cfg': [9, 2, 3] }, 'what the game wrote is kept');
// the next visit: put back before the game starts
glue.set_manifest(JSON.stringify(manifest));
for (const [path, data] of files.kept()) glue.file_kept(path, data);
await scheduler.run('selftest_kept');
assert.equal(glue.selftest_files_result(), 'registry a=1; autosave 9 2 3; gone no');
// a full or refused storage loses only the keeping
const { warn } = console;
const warned = [];
console.warn = (...args) => warned.push(args.join(' '));
const problems = [];
files.configure({ memory: ex.memory, arrived: glue.file_arrived, failed: glue.file_failed, cache, fetcher, storage, problem: (error) => problems.push(error.message) });
storage.setItem = () => {
	throw new Error('QuotaExceededError');
};
glue.set_manifest(JSON.stringify(manifest));
console.error = () => {};
await scheduler.run('selftest_files');
console.error = error;
console.warn = warn;
assert.match(glue.selftest_files_result(), /written back yes/, 'the game goes on');
assert(warned.some((line) => line.includes('registry.txt')), 'and the page says what is not kept');
assert(files.failures().includes('FCopLAPD/registry.txt'), 'remembered for Export');
assert(problems.length, 'and the player is told');

// after an import or Forget, nothing the game writes is kept
storage.setItem = (key, value) => stored.set(key, String(value));
stored.clear();
files.freeze();
glue.set_manifest(JSON.stringify(manifest));
console.error = () => {};
await scheduler.run('selftest_files');
console.error = error;
assert.equal(stored.size, 0, 'nothing written back');

// a later visit: the same size comes from what was kept, another size is fetched again
fetched.length = 0;
assert.equal(new TextDecoder().decode(await files.load('FCopLAPD/Missions/M2C', 5)), 'hello');
assert.deepEqual(fetched, [], 'kept from before');
await files.load('FCopLAPD/Missions/M2C', 6);
assert.deepEqual(fetched, ['FCopLAPD/Missions/M2C'], 'a changed file is fetched again');

// the same size changed again (a setting saved natively keeps its length): fetched again
fetched.length = 0;
await files.load('FCopLAPD/Missions/M2C', 5, 1);
await files.load('FCopLAPD/Missions/M2C', 5, 2);
assert.deepEqual(fetched, ['FCopLAPD/Missions/M2C', 'FCopLAPD/Missions/M2C'], 'a later change is fetched again');

// the program: kept by its build's address and not asked for again, the last build's let go
const held = new Map();
const shelf = {
	open: async () => ({
		match: async (address) => (held.has(address) ? new Response(held.get(address)) : undefined),
		put: async (address, response) => {
			held.set(address, await response.arrayBuffer());
		},
		keys: async () => [...held.keys()].map((url) => ({ url })),
		delete: async (request) => held.delete(request.url),
	}),
};
const asked = [];
const from = async (address) => {
	asked.push(address);
	return new Response(`program at ${address}`);
};
const program = async (address, store = shelf) => {
	const response = await files.program(address, { store, from });
	await files.programKept;
	return response.text();
};
const [one, two] = ['https://here/v-1/fcop_bg.wasm', 'https://here/v-2/fcop_bg.wasm'];
assert.equal(await program(one), `program at ${one}`);
assert.equal(await program(one), `program at ${one}`, 'the next visit');
assert.deepEqual(asked, [one], 'asked for once');
await program(two);
assert.deepEqual([...held.keys()], [two], 'a new build takes the old one’s place');
assert.equal(await program(two, undefined), `program at ${two}`, 'a browser that keeps nothing');

clearTimeout(limit);
scheduler.close();
console.log('files: ok');
