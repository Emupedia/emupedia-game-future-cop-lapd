// Which tests a change calls for (select.mjs), with made-up lists of changed files.
//   node wasm/test/selection.mjs
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { BROWSER, NODE, SITE, affected, fresh, rustTests } from './select.mjs';

const run = (...files) => affected(files);
const sorted = (s) => [...s].sort();
const none = (r) => assert.deepEqual([sorted(r.checks), r.lib, sorted(r.suites), r.build], [[], false, [], false], JSON.stringify(r.why));
const everything = (r) => {
	for (const name of BROWSER) assert(r.checks.has(name), `${name}: ${[...r.checks]}`);
	assert(r.lib && r.suites.has('*') && r.build);
};

// every check the runner knows is a file
for (const name of [...NODE, ...SITE, ...BROWSER]) assert(existsSync(fileURLToPath(new URL(`${name}.mjs`, import.meta.url))), `${name}.mjs`);

// words and pictures call for nothing
none(run('README.md', 'PLAN.md', 'CLAUDE.md', 'wasm/docs/a.md', 'assets/screenshots/x.png', '.github/workflows/build.yml'));

// a check changed: itself, with no build; the drivers they share: every browser check
assert.deepEqual(sorted(run('wasm/test/pause.mjs').checks), ['pause']);
assert.equal(run('wasm/test/pause.mjs').build, false);
assert.deepEqual(sorted(run('wasm/test/game.mjs').checks), sorted(BROWSER));
assert.deepEqual(sorted(run('wasm/test/run.mjs').checks), ['runner']);
assert.deepEqual(sorted(run('wasm/test/select.mjs').checks), ['selection']);

// one part of the game: the checks that look at it, the unit tests, a build
const software = run('src/platform/sw_raster.rs');
assert.deepEqual(sorted(software.checks), ['renderer', 'sw-raster']);
assert(software.lib && software.build);
assert.deepEqual(sorted(software.suites), ['web_rules']);
const dialogs = run('src/platform/dialog/extend.rs').checks;
for (const name of ['pause', 'menu', 'shell', 'shell-data', 'capture', 'saves', 'renderer', 'music', 'highlight']) assert(dialogs.has(name), name);
assert(!dialogs.has('sw-raster') && !dialogs.has('effects'), [...dialogs].join());
assert.deepEqual(sorted(run('src/platform/highlight.rs').checks), ['highlight']);
assert.deepEqual(sorted(run('src/platform/menumusic.rs', 'src/ps1.rs').checks), ['music']);
assert.deepEqual(sorted(run('wasm/web/landing-art.css').checks), ['landing', 'landing-art']);
assert.equal(run('wasm/web/landing-art.css').lib, false);
assert.deepEqual(sorted(run('wasm/publish.mjs').checks), ['publishing']);
assert.equal(run('wasm/publish.mjs').build, false);

// the menu's and the game bar's checks are split by area: a change calls for its areas only
const areas = {
	'src/platform/mouse.rs': ['capture', 'menu', 'pause', 'shell-keys'],
	'src/platform/dshow.rs': ['video'],
	'src/mpeg/video.rs': ['video'],
	'src/platform/dsound.rs': ['menu', 'mission', 'music', 'video'],
	'src/platform/glide.rs': ['context-lost', 'effects', 'highlight', 'mission', 'pause', 'renderer'],
	'src/platform/gl.rs': ['context-lost', 'effects', 'highlight', 'menu', 'mission', 'pause', 'renderer', 'video'],
	'src/platform/fps.rs': ['menu', 'mission', 'shell', 'shell-keys'],
	'wasm/tools/movies.mjs': ['movies', 'video'],
	'wasm/web/game-keys.js': ['game-keys', 'shell-keys'],
	'wasm/web/saved-data.js': ['saved-data', 'shell-data'],
	'wasm/test/bar.mjs': ['shell', 'shell-data', 'shell-keys'],
};
for (const [file, checks] of Object.entries(areas)) assert.deepEqual(sorted(run(file).checks), checks, file);

// only the computer's own build: unit tests, no browser
const native = run('src/platform/dualsense.rs', 'src/splash.rs', 'launcher/src/main.rs');
assert.deepEqual([sorted(native.checks), native.lib, native.build], [[], true, false]);

// a Rust test: that one
assert.deepEqual([sorted(run('tests/smc.rs').suites), run('tests/smc.rs').checks.size], [['smc'], 0]);
assert(run('tests/common/mod.rs').suites.has('*'));

// the translation, the build's settings and anything no rule knows: everything
for (const file of ['src/lift.rs', 'src/translate/emit.rs', 'src/rt.rs', 'data/symbols.txt', 'Cargo.lock', 'src/new_thing.rs', 'something.bin']) everything(run(file));

// the Rust tests one by one, so that each is passed, or due, by what it covers
const suites = ['smc', 'web_rules'];
assert.deepEqual(rustTests(run('src/lift.rs'), suites), ['lib', 'suite:smc', 'suite:web_rules']);
assert.deepEqual(rustTests(run('src/platform/mouse.rs'), suites), ['lib', 'suite:web_rules']);
assert.deepEqual(rustTests(run('tests/smc.rs'), suites), ['suite:smc']);
assert.deepEqual(rustTests(run('README.md'), suites), []);

// what has passed on exactly these files is not run again
assert.deepEqual(fresh(['a', 'b', 'c'], { a: '1', b: '2' }, { a: '1', b: '3', c: '4' }), ['b', 'c']);
console.log('selection: ok');
