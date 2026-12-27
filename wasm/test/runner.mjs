// run.mjs with made-up checks: one runs after another; at the first failure none further is
// begun (FCOP_KEEP_GOING=1 runs them all); a check over its time is stopped with whatever it
// started (a browser), and nothing is left in the temporary folder.
//   node wasm/test/runner.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const temp = mkdtempSync(join(tmpdir(), 'fcop-runner-'));
const run = fileURLToPath(new URL('run.mjs', import.meta.url));
const at = (name) => join(temp, name);
const lit = (text) => JSON.stringify(text);
const check = (name, code) => {
	writeFileSync(at(name), code);
	return at(name);
};
const fails = check('fails.mjs', "console.log('Error: made to fail');\nprocess.exit(1);\n");
// a long check with a "browser" of its own: both would write their mark if left running
const slow = check(
	'slow.mjs',
	`import { spawn } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
writeFileSync(${lit(at('profile.txt'))}, mkdtempSync(join(tmpdir(), 'fcop-chrome-')));
spawn(process.execPath, ['-e', ${lit(`setTimeout(() => require('fs').writeFileSync(${lit(at('browser-mark'))}, ''), 6000)`)}], { stdio: 'ignore' });
setTimeout(() => writeFileSync(${lit(at('slow-mark'))}, ''), 6000);
`,
);
// writes down when it ran
const stamp = (name) => check(`${name}.mjs`, `import { writeFileSync } from 'node:fs';\nconst from = Date.now();\nawait new Promise((done) => setTimeout(done, 1000));\nwriteFileSync(${lit(at(`${name}.txt`))}, from + ' ' + Date.now());\n`);
const times = (name) => readFileSync(at(`${name}.txt`), 'utf8').split(' ').map(Number);
const go = (checks, env = {}) => spawnSync(process.execPath, [run, ...checks], { env: { ...process.env, FCOP_KEEP_GOING: '', FCOP_LIMIT: '', SHOTS: '', ...env }, encoding: 'utf8', timeout: 60_000 });
try {
	// (one after another, whatever is asked)
	const both = go([stamp('one'), stamp('two')], { FCOP_JOBS: '2' });
	assert.equal(both.status, 0, both.stdout + both.stderr);
	assert(times('two')[0] >= times('one')[1], 'the second begins when the first has ended');

	const stopped = go([fails, stamp('later')]);
	assert.equal(stopped.status, 1, stopped.stdout + stopped.stderr);
	assert.match(stopped.stdout, /FAILED fails[\s\S]*made to fail/);
	assert.match(stopped.stdout, /1 failed, 1 not run/);
	assert(!existsSync(at('later.txt')), 'none is begun after');

	assert.equal(go([fails, stamp('later')], { FCOP_KEEP_GOING: '1' }).status, 1);
	assert(existsSync(at('later.txt')), 'kept going, every check runs');

	const over = go([slow], { FCOP_LIMIT: '3' });
	assert.equal(over.status, 1, over.stdout + over.stderr);
	assert.match(over.stdout, /FAILED slow[\s\S]*not done after 3 s/);
	await new Promise((done) => setTimeout(done, 5_000));
	assert(!existsSync(at('slow-mark')), 'a check over its time is stopped');
	assert(!existsSync(at('browser-mark')), 'and what it started');
	assert(!existsSync(readFileSync(at('profile.txt'), 'utf8')), 'and its temporary folder is gone');
	console.log('runner: ok');
} finally {
	rmSync(temp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
