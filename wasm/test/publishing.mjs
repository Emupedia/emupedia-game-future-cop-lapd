// publish.mjs with a made-up site and data: every program file is in a folder named for what is
// in it, so a deploy never hands out an old script with a new program (the site's CDN keeps .js
// files ten minutes and not .wasm); the folder of the publish before stays, for the pages that
// still point at it.
//   node wasm/test/publishing.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const temp = mkdtempSync(join(tmpdir(), 'fcop-publish-'));
const put = (path, text) => {
	mkdirSync(dirname(join(temp, path)), { recursive: true });
	writeFileSync(join(temp, path), text);
};
try {
	put('site/index.html', '<!doctype html>\n<head>\n\t<meta charset="utf-8">\n\t<link rel="icon" href="favicon.ico">\n\t<link rel="stylesheet" href="shell/style.css">\n\t<link rel="stylesheet" href="art.css">\n</head>\n<script type="module" src="main.js"></script>\n');
	put('site/main.js', "import './fcop.js';\n");
	put('site/fcop.js', '// glue\n');
	put('site/fcop_bg.wasm', 'program one');
	put('site/fcop.d.ts', 'types');
	put('site/shell/style.css', 'body {}');
	put('site/art.css', 'p {}');
	put('site/shell/bar.js', '// bar\n');
	put('site/favicon.ico', 'icon');
	put('data/FCopLAPD/missions/M2C', 'mission');

	const script = fileURLToPath(new URL('../publish.mjs', import.meta.url));
	const publish = () => execFileSync(process.execPath, [script, '--site', join(temp, 'site'), '--out', join(temp, 'docs'), '--data', join(temp, 'data'), '--data-root', '/data-of-it/'], { stdio: 'pipe' });
	const docs = (path) => readFileSync(join(temp, 'docs', path), 'utf8');
	const top = () => readdirSync(join(temp, 'docs'));
	const builds = () => top().filter((name) => name.startsWith('v-')).sort();
	const build = () => JSON.parse(docs('version.json')).build;

	publish();
	const first = build();
	assert.deepEqual(builds(), [first]);
	for (const file of ['main.js', 'fcop.js', 'fcop_bg.wasm', 'data-root.js', 'shell/bar.js', 'shell/style.css']) docs(`${first}/${file}`);
	assert.deepEqual(top().filter((name) => /\.(js|wasm|ts)$/.test(name) || name === 'shell'), [], 'no program file at a fixed address');
	assert(docs('index.html').includes(`src="${first}/main.js"`), 'the page loads the program from its folder');
	assert(docs('index.html').includes(`href="${first}/shell/style.css"`), 'and the shell’s style');
	assert(docs('index.html').includes(`href="${first}/art.css"`), 'a style sheet of the page’s own too');
	assert(docs('index.html').includes('href="favicon.ico"'), 'the page’s own files stay');
	assert(docs('404.html').includes('version.json'), '404.html looks for a file only the root has');
	assert(docs(`${first}/data-root.js`).includes("DATA_ROOT = '/data-of-it/'"));
	assert(docs('manifest.json').includes('missions/M2C'));

	publish();
	assert.equal(build(), first, 'the same files, the same addresses');

	put('site/fcop_bg.wasm', 'program two');
	publish();
	const second = build();
	assert.notEqual(second, first, 'another program, another folder');
	assert.deepEqual(builds(), [first, second].sort(), 'the folder before stays');
	assert.equal(docs(`${first}/fcop_bg.wasm`), 'program one', 'as it was');
	publish();
	assert.deepEqual(builds(), [first, second].sort(), 'publishing the same again keeps it');

	put('site/shell/bar.js', '// bar two\n');
	publish();
	assert.deepEqual(builds(), [second, build()].sort(), 'only the one before');
	console.log('publishing: ok');
} finally {
	rmSync(temp, { recursive: true, force: true });
}
