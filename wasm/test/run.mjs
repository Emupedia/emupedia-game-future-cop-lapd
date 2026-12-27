// Runs the browser checks one after another, each with its own server and hidden Chrome:
//   node wasm/test/run.mjs [name ...]     (after: node wasm/build.mjs --test)
// Without names, all of them, the quick and basic ones first. At the first failure the run ends
// (FCOP_KEEP_GOING=1 runs them all). Never two at once: each is a game drawing all the time, and
// on one graphics card several take longer together than in turn. A check not done after
// FCOP_LIMIT seconds (900) is stopped with what it started. FCOP_DATA as the checks take it;
// SHOTS=<folder> keeps each check's pictures and words in <folder>/<name>.
import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ALL = ['landing', 'context-lost', 'music', 'capture', 'saves', 'pause', 'renderer', 'shell', 'menu', 'highlight', 'effects'];
const names = process.argv.length > 2 ? process.argv.slice(2) : ALL;
const limit = Number(process.env.FCOP_LIMIT || 900);
const keepGoing = !!process.env.FCOP_KEEP_GOING;
const started = Date.now();
const seconds = (since) => `${Math.round((Date.now() - since) / 1000)} s`;
// the checks' temporary files (the browsers' profiles): removed with the run, also a stopped one
const temp = mkdtempSync(join(tmpdir(), 'fcop-run-'));
let running;
let passed = 0;
let failed = 0;
let stopped = false;

/** A check's process and everything it started. */
function stop(child) {
	if (process.platform === 'win32') spawnSync('taskkill', ['/pid', String(child.pid), '/t', '/f'], { stdio: 'ignore' });
	else {
		try {
			process.kill(-child.pid, 'SIGKILL');
		} catch {
			// (it has ended)
		}
	}
}
for (const signal of ['SIGINT', 'SIGTERM']) {
	process.on(signal, () => {
		stopped = true;
		if (running) stop(running);
	});
}

/** The check in `file` run to its end: its exit status and what it said. */
function check(file, env) {
	let out = '';
	return new Promise((done) => {
		const child = spawn(process.execPath, [file], { env, detached: process.platform !== 'win32' });
		running = child;
		const late = setTimeout(() => {
			out += `\nError: not done after ${limit} s`;
			stop(child);
		}, limit * 1000);
		const heard = (data) => {
			out += data;
			if (env.SHOTS) appendFileSync(join(env.SHOTS, 'log.txt'), data);
		};
		child.stdout.on('data', heard);
		child.stderr.on('data', heard);
		child.on('close', (code) => {
			clearTimeout(late);
			running = undefined;
			done({ code, out });
		});
	});
}

for (const given of names) {
	if (stopped) break;
	const file = given.endsWith('.mjs') ? resolve(given) : fileURLToPath(new URL(`${given}.mjs`, import.meta.url));
	const name = basename(file, '.mjs');
	const from = Date.now();
	const env = { ...process.env, TEMP: temp, TMP: temp, TMPDIR: temp };
	if (env.SHOTS) mkdirSync((env.SHOTS = join(env.SHOTS, name)), { recursive: true });
	const { code, out } = await check(file, env);
	if (code === 0) {
		passed++;
		console.log(`ok     ${name} (${seconds(from)})`);
	} else if (!stopped) {
		failed++;
		// what went wrong, in the check's own words
		const said = out.split('\n').filter((line) => /Error|not within|assert/i.test(line) && !/^\s+at /.test(line)).slice(0, 4);
		console.log(`FAILED ${name} (${seconds(from)})\n  ${said.join('\n  ')}`);
		stopped = !keepGoing;
	}
}
rmSync(temp, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
const notRun = names.length - passed - failed;
console.log(`${passed} of ${names.length} checks ok${failed ? `, ${failed} failed` : ''}${notRun ? `, ${notRun} not run` : ''} in ${seconds(started)}`);
process.exit(failed || notRun ? 1 : 0);
