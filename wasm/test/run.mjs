// Runs the tests one after another, the browser checks each with its own server and hidden
// Chrome:
//   node wasm/test/run.mjs [--since <ref>] [--all] [--list] [name ...]
// Without names: what the changed files call for (select.mjs; changed: not committed, with
// --since <ref> also what was committed after it), less what has passed on exactly the files it
// covers before. --all: everything, passed or not. --list: only what would run. With names: those
// checks. The cheapest first: node checks, the Rust tests, the build (only when what it is made
// from changed since the last one), then the checks of the built site and in the browser, the
// quickest first. At the first failure the run ends (FCOP_KEEP_GOING=1 runs them all). Never two
// at once: each is a game drawing all the time, and on one graphics card several take longer
// together than in turn. A check not done after FCOP_LIMIT seconds (900) is stopped with what it
// started. FCOP_DATA as the browser checks take it, FCOP_EXE as the build does; SHOTS=<folder>
// keeps each check's pictures and words in <folder>/<name>; FCOP_TIMING=<folder> where each
// check's time went (cdp.mjs). What passed, how long it took and what was built are kept in
// wasm/build/test-state.json.
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BROWSER, NODE, SITE, affected, fresh, rustTests } from './select.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const STATE = join(root, 'wasm/build/test-state.json');
const BUILT = join(root, 'wasm/build/site/fcop_bg.wasm');
const KNOWN = [...NODE, ...SITE, ...BROWSER];
const limit = Number(process.env.FCOP_LIMIT || 900);
const keepGoing = !!process.env.FCOP_KEEP_GOING;
const started = Date.now();
const seconds = (since) => `${Math.round((Date.now() - since) / 1000)} s`;

const args = process.argv.slice(2);
const flag = (name) => args.includes(name) && !!args.splice(args.indexOf(name), 1);
const all = flag('--all');
const list = flag('--list');
const since = args.includes('--since') ? args.splice(args.indexOf('--since'), 2)[1] : 'HEAD';
const named = args.length > 0;

/** git's answer as a list of paths. */
const git = (...what) => {
	const r = spawnSync('git', [...what, '-z'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 });
	if (r.status !== 0) throw new Error(`git ${what.join(' ')}: ${r.stderr}`);
	return r.stdout.split('\0').filter(Boolean);
};

/** A fingerprint of `paths` as they are now (a folder, as a submodule: all in it). */
function fingerprint(paths) {
	const hash = createHash('sha256');
	const add = (path) => {
		const at = join(root, path);
		if (!existsSync(at)) return hash.update(`${path}\0gone\0`);
		if (statSync(at).isDirectory()) {
			for (const entry of readdirSync(at).sort()) if (entry !== '.git') add(`${path}/${entry}`);
			return;
		}
		hash.update(`${path}\0`).update(readFileSync(at));
	};
	[...paths].sort().forEach(add);
	return hash.digest('hex');
}

const state = existsSync(STATE) ? JSON.parse(readFileSync(STATE, 'utf8')) : {};
state.passed ??= {};
state.times ??= {};
const keep = () => {
	mkdirSync(join(root, 'wasm/build'), { recursive: true });
	writeFileSync(STATE, `${JSON.stringify(state, null, '\t')}\n`);
};

// what every name (a check, "lib", a suite as "suite:x", "build") covers
let covers;
function coverOf(name) {
	if (!covers) {
		covers = {};
		const cover = (name, file) => (covers[name] ??= []).push(file);
		for (const file of new Set([...git('ls-files'), ...git('ls-files', '--others', '--exclude-standard')])) {
			const r = affected([file]);
			r.checks.forEach((name) => cover(name, file));
			r.suites.forEach((suite) => cover(`suite:${suite}`, file));
			if (r.lib) cover('lib', file);
			if (r.build) cover('build', file);
		}
	}
	return name.startsWith('suite:') ? [...(covers[name] ?? []), ...(covers['suite:*'] ?? [])] : (covers[name] ?? []);
}
const prints = {};
const print = (name) => (prints[name] ??= fingerprint(coverOf(name)));

// what to run
let checks;
let rust = [];
if (named) checks = args;
else {
	const changed = [...git('diff', '--name-only', '--no-renames', since), ...git('ls-files', '--others', '--exclude-standard')];
	const r = all ? { checks: new Set(KNOWN), lib: true, suites: new Set(['*']), why: {} } : affected(changed);
	checks = [...r.checks];
	rust = rustTests(r, readdirSync(join(root, 'tests')).filter((f) => f.endsWith('.rs')).map((f) => f.slice(0, -3)));
	if (!all) {
		const due = fresh([...checks, ...rust], state.passed, Object.fromEntries([...checks, ...rust].map((n) => [n, print(n)])));
		const done = [...checks, ...rust].filter((n) => !due.includes(n));
		checks = checks.filter((n) => due.includes(n));
		rust = rust.filter((n) => due.includes(n));
		console.log(`changed since ${since}: ${changed.length} files`);
		for (const name of checks) console.log(`  ${name}: ${r.why[name]}`);
		if (done.length) console.log(`  passed on these files already: ${done.join(' ')}`);
	}
}
// (the quickest first, by the last runs; those never run keep their place in the list)
const order = (group) => checks.filter((n) => group.includes(n)).sort((a, b) => (state.times[a] ?? 1e9) - (state.times[b] ?? 1e9) || group.indexOf(a) - group.indexOf(b));
const paths = checks.filter((n) => !KNOWN.includes(n));
const site = [...order(SITE), ...order(BROWSER)];
const built = () => existsSync(BUILT) && state.built?.at === statSync(BUILT).mtimeMs && state.built.inputs === print('build');
const plan = [
	...order(NODE).map((name) => ({ name, check: name })),
	...paths.map((name) => ({ name, check: name })),
	...(rust.length ? [{ name: `rust (${rust.length === 1 ? rust[0] : `${rust.length} test sets`})`, rust }] : []),
	...(site.length && !built() ? [{ name: 'build', build: true }] : []),
	...site.map((name) => ({ name, check: name })),
];
if (list) {
	console.log(plan.length ? `would run: ${plan.map((s) => s.name).join(', ')}` : 'nothing to run');
	process.exit(0);
}
// (said at once, not minutes into the run)
if (site.some((n) => BROWSER.includes(n)) && !process.env.FCOP_DATA) {
	console.error('set FCOP_DATA to your game data folder');
	process.exit(2);
}
if (plan.some((s) => s.build) && !process.env.FCOP_EXE) {
	console.error('set FCOP_EXE to your FCopLAPD.exe: the sources changed, the site is built first');
	process.exit(2);
}

// the checks' temporary files (the browsers' profiles): removed with the run, also a stopped one
const temp = mkdtempSync(join(tmpdir(), 'fcop-run-'));
let running;
let passed = 0;
let failed = 0;
let stopped = false;

/** A process and everything it started. */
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

/** A program run to its end, at most `late` seconds: its exit status and what it said. */
function run(command, commandArgs, env, late = limit) {
	let out = '';
	return new Promise((done) => {
		const child = spawn(command, commandArgs, { env, detached: process.platform !== 'win32' });
		running = child;
		const timer = setTimeout(() => {
			out += `\nError: not done after ${late} s`;
			stop(child);
		}, late * 1000);
		const heard = (data) => {
			out += data;
			if (env.SHOTS) appendFileSync(join(env.SHOTS, 'log.txt'), data);
		};
		child.stdout.on('data', heard);
		child.stderr.on('data', heard);
		child.on('error', (error) => (out += `\nError: ${error.message}`));
		child.on('close', (code) => {
			clearTimeout(timer);
			running = undefined;
			done({ code, out });
		});
	});
}

for (const step of plan) {
	if (stopped) break;
	const from = Date.now();
	const env = { ...process.env, TEMP: temp, TMP: temp, TMPDIR: temp };
	let name = step.name;
	let result;
	let records = [];
	let said = /Error|not within|assert/i;
	if (step.check) {
		const file = step.check.endsWith('.mjs') ? resolve(step.check) : join(root, `wasm/test/${step.check}.mjs`);
		name = basename(file, '.mjs');
		if (env.SHOTS) mkdirSync((env.SHOTS = join(env.SHOTS, name)), { recursive: true });
		result = await run(process.execPath, [...(SITE.includes(name) ? ['--experimental-wasm-jspi'] : []), file], env);
		records = KNOWN.includes(step.check) ? [step.check] : [];
	} else if (step.build) {
		said = /^error|Error|failed/;
		result = await run(process.execPath, [join(root, 'wasm/build.mjs'), '--test'], { ...process.env }, 3600);
		if (result.code === 0) state.built = { inputs: print('build'), at: statSync(BUILT).mtimeMs };
	} else {
		// (with the translator's feature: without it its tests are left out, and pass unseen)
		// (named one by one: the examples are not built. Incremental: after a one-line change the
		// tests build in 19 s, not 161)
		const which = [...(step.rust.includes('lib') ? ['--lib'] : []), ...step.rust.filter((n) => n.startsWith('suite:')).flatMap((n) => ['--test', n.slice(6)])];
		said = /^error|FAILED|panicked/;
		result = await run('cargo', ['test', '--release', '--manifest-path', join(root, 'Cargo.toml'), '--features', 'translate', ...which], { ...process.env, CARGO_PROFILE_RELEASE_INCREMENTAL: 'true' }, 3600);
		records = step.rust;
	}
	// (with timing asked for, the builds' and the Rust tests' own words are kept beside it)
	if (process.env.FCOP_TIMING && !step.check) writeFileSync(join(process.env.FCOP_TIMING, `${step.build ? 'build' : 'cargo'}.log`), result.out);
	if (result.code === 0) {
		passed++;
		state.times[name] = Math.round((Date.now() - from) / 100) / 10;
		for (const record of records) state.passed[record] = print(record);
		console.log(`ok     ${name} (${seconds(from)})`);
	} else if (!stopped) {
		failed++;
		// what went wrong, in the test's own words
		const lines = result.out.split('\n').filter((line) => said.test(line) && !/^\s+at /.test(line)).slice(0, 4);
		console.log(`FAILED ${name} (${seconds(from)})\n  ${lines.join('\n  ')}`);
		stopped = !keepGoing;
	}
	if (records.length || step.build) keep();
}
rmSync(temp, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
const notRun = plan.length - passed - failed;
console.log(`${passed} of ${plan.length} checks ok${failed ? `, ${failed} failed` : ''}${notRun ? `, ${notRun} not run` : ''} in ${seconds(started)}`);
process.exit(failed || notRun ? 1 : 0);
