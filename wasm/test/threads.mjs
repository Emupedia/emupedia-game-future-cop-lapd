// Guest threads as paused stacks:
//   node --experimental-wasm-jspi wasm/test/threads.mjs     (after: node wasm/build.mjs --test)
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const site = new URL('../build/site/', import.meta.url);
const glue = await import(new URL('fcop.js', site));
const { drive } = await import(new URL('sched.js', site));
const ex = await glue.default({ module_or_path: await readFile(new URL('fcop_bg.wasm', site)) });
const scheduler = drive(ex);
const limit = setTimeout(() => {
	console.error('threads: nothing finished in 20 s');
	process.exit(1);
}, 20_000);

await scheduler.run('selftest_threads');
assert.equal(glue.selftest_result(), 'turns a1 b1 a2 b2 a3 b3; woke 10 20; timed out yes; spin ended yes; spoiled 0; fresh yes');

// hidden 200 ms in the middle of a 20 ms sleep: nothing runs, and the guest's clock does not see
// the time away
const started = performance.now();
const asleep = scheduler.run('selftest_hidden');
setTimeout(() => scheduler.hidden(true), 5);
setTimeout(() => scheduler.hidden(false), 205);
await asleep;
assert(performance.now() - started >= 200, `it went on while hidden (${performance.now() - started} ms)`);
assert(glue.selftest_guest_ms() < 60, `the guest's clock moved ${glue.selftest_guest_ms()} ms`);

clearTimeout(limit);
scheduler.close();
console.log('threads: ok');
