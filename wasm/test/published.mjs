// The published site in docs/, served as GitHub Pages serves it (the game at its path, the data
// at its own, both on one host): its list matches the data, the game starts, plays its intro,
// and a mission loads; every script and the program come from the one folder of this publish; a
// wrong address below the site still opens the game.
//   node wasm/publish.mjs ...   then   FCOP_DATA=<the published data folder> node wasm/test/published.mjs
// CHROME names the browser. SHOTS=<folder> also saves a picture of the mission.
import assert from 'node:assert/strict';
import { createReadStream } from 'node:fs';
import { readdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { manifest } from '../tools/manifest.mjs';
import { namedFolder } from '../tools/private.mjs';
import { launch } from './cdp.mjs';

const data = process.env.FCOP_DATA;
if (!data) {
	console.error('set FCOP_DATA to the folder of the published data');
	process.exit(2);
}
const docs = fileURLToPath(new URL('../../docs', import.meta.url));
const text = (path) => readFile(join(docs, path), 'utf8');
const { build } = JSON.parse(await text('version.json'));
const settings = await text(`${build}/data-root.js`);
const dataRoot = /DATA_ROOT = '([^']+)'/.exec(settings)[1];
const listPath = /MANIFEST = '([^']+)'/.exec(settings)[1];
assert(dataRoot.startsWith('/') && dataRoot.endsWith('/'), 'the data has its own path on the host');

// the list in docs/ is the data's, and the build is the player's (no hooks for the checks)
const listed = JSON.parse(await text(listPath));
const there = await manifest(resolve(data));
assert.deepEqual(listed.map(([p, size]) => `${p} ${size}`).sort(), there.map(([p, size]) => `${p} ${size}`).sort(), 'the list is the data folder’s');
assert(!/depth_buffer|set_effect/.test(await text(`${build}/fcop.js`)), 'no test hooks in the published build');
for (const file of ['.nojekyll', '404.html', 'logo.png', 'favicon.ico']) await stat(join(docs, file));
const root = fileURLToPath(new URL('../..', import.meta.url));
for (const entry of await readdir(docs, { recursive: true, withFileTypes: true })) {
	if (entry.isFile()) assert(!namedFolder(await readFile(join(entry.parentPath, entry.name)), root), `${entry.name} names a folder of this computer`);
}

const SITE = '/emupedia-game/';
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.wasm': 'application/wasm', '.json': 'application/json', '.mp4': 'video/mp4', '.png': 'image/png', '.ico': 'image/x-icon', '.svg': 'image/svg+xml' };
const missing = [];
const served = [];
const program = new Set(); // the scripts, styles and .wasm the page asked for
const server = createServer(async (request, response) => {
	const path = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
	const [root, rest] = path.startsWith(dataRoot) ? [resolve(data), path.slice(dataRoot.length)] : path.startsWith(SITE) ? [docs, path.slice(SITE.length) || 'index.html'] : [undefined, ''];
	const file = root && resolve(root, rest);
	const found = file && file.startsWith(root + sep) ? await stat(file).catch(() => null) : null;
	if (!found?.isFile()) {
		if (!path.endsWith('favicon.ico')) missing.push(path);
		// (Pages answers a wrong address below a site with its 404.html)
		if (path.startsWith(SITE)) return response.writeHead(404, { 'Content-Type': TYPES['.html'] }).end(await text('404.html'));
		return response.writeHead(404).end();
	}
	served.push(path);
	if (path.startsWith(SITE) && /\.(js|wasm|css)$/.test(path)) program.add(path.slice(SITE.length));
	response.writeHead(200, { 'Content-Type': TYPES[extname(file).toLowerCase()] ?? 'application/octet-stream', 'Content-Length': found.size });
	if (request.method === 'HEAD') return response.end();
	createReadStream(file).pipe(response);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const url = `http://127.0.0.1:${server.address().port}${SITE}`;

const browser = await launch();
try {
	const page = await browser.page();
	await page.resize(1280, 960);
	await page.open(url);
	const ready = `document.getElementById('status')?.textContent === 'Click to play'`;
	await page.until(ready, 120_000);
	assert.match(await page.evaluate(`getComputedStyle(document.getElementById('status')).borderImageSource`), /^url\("data:image\/png/, 'the landing page wears the menu’s art');
	await page.click(320, 240);
	// the intro movie plays, from the H.264 copy
	await page.until(`(document.querySelector('video#movie')?.currentTime ?? 0) > 0.5`, 90_000);
	for (let quiet = 0, k = 0; quiet < 6; k++, await page.sleep(500)) {
		assert(k < 200, 'the movies end');
		const playing = await page.evaluate(`!!document.querySelector('video#movie')`);
		quiet = playing ? 0 : quiet + 1;
		if (playing) await page.key('Space', 32, ' ');
	}
	for (let k = 0; (await page.screenshot()).length <= 50_000; k++, await page.sleep(500)) assert(k < 180, 'the menu is painted');
	await page.sleep(1000);
	await page.click(484, 303); // START
	for (let k = 0; !served.some((p) => /missions\/M2C$/i.test(p)); k++) {
		assert(k < 90, 'the first mission is loaded');
		await page.sleep(1000);
		if (await page.evaluate(`!!document.querySelector('video#movie')`)) await page.key('Space', 32, ' ');
	}
	await page.sleep(20_000);
	if (process.env.SHOTS) await writeFile(join(process.env.SHOTS, 'published.png'), Buffer.from(await page.screenshot(), 'base64'));
	assert.deepEqual(page.errors, [], 'no errors');
	assert.deepEqual(missing, [], 'nothing asked for that is not there');
	for (const file of ['main.js', 'fcop.js', 'fcop_bg.wasm', 'shell/style.css']) assert(program.has(`${build}/${file}`), `${file} is loaded`);
	assert.deepEqual([...program].filter((path) => !path.startsWith(`${build}/`)), [], 'every script and the program come from this publish’s folder');

	// a wrong address below the site opens the game
	const other = await browser.page();
	await other.open(`${url}some/old/address`);
	await other.until(ready, 120_000);
	console.log('published: ok');
} finally {
	await browser.close();
	server.close();
}
