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
files.configure({ memory: ex.memory, arrived: glue.file_arrived, failed: glue.file_failed, cache, fetcher });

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

clearTimeout(limit);
scheduler.close();
console.log('files: ok');
