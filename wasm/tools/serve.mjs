// Serves the built site and your game data, to play it on this computer:
//   node wasm/tools/serve.mjs --data <folder holding FCopLAPD and Video> [--port 8410]
//                             [--site wasm/build/site] [--movies wasm/build/movies]
// (FCOP_DATA can name the data folder instead.) It only reads, and listens on 127.0.0.1 only.
// The H.264 copies of the movies made by wasm/tools/movies.mjs are offered beside the originals.
import { createReadStream } from 'node:fs';
import { readdir, stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const option = (name) => {
	const at = process.argv.indexOf(name);
	return at > 0 ? process.argv[at + 1] : undefined;
};
const site = resolve(option('--site') ?? fileURLToPath(new URL('../build/site', import.meta.url)));
const dataGiven = option('--data') ?? process.env.FCOP_DATA;
if (!dataGiven) {
	console.error('usage: node serve.mjs --data <folder holding FCopLAPD and Video> [--port 8410] [--site <built site>]');
	process.exit(2);
}
const data = resolve(dataGiven);
const movies = resolve(option('--movies') ?? fileURLToPath(new URL('../build/movies', import.meta.url)));
const port = Number(option('--port') ?? 8410);

// (a style sheet of the wrong type is ignored by the browser, and an SVG not shown)
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon', '.ttf': 'font/ttf', '.txt': 'text/plain; charset=utf-8', '.wasm': 'application/wasm', '.json': 'application/json', '.mp4': 'video/mp4' };
// the game's program is built into the site; no program is handed out
const PROGRAMS = /\.(exe|dll)$/i;

/** Every data file below `dir`, as [path, size, time of its last change]. */
async function list(dir, under, out) {
	for (const entry of await readdir(dir, { withFileTypes: true })) {
		const path = `${under}/${entry.name}`;
		if (entry.isDirectory()) await list(join(dir, entry.name), path, out);
		else if (entry.isFile() && !PROGRAMS.test(entry.name)) {
			const found = await stat(join(dir, entry.name));
			out.push([path, found.size, Math.floor(found.mtimeMs)]);
		}
	}
}

async function manifest() {
	const out = [];
	for (const entry of await readdir(data, { withFileTypes: true })) {
		if (entry.isDirectory() && /^(fcoplapd|video)$/i.test(entry.name)) await list(join(data, entry.name), entry.name, out);
	}
	// each movie's copy, listed beside it unless the data has one of its own
	const there = new Set(out.map(([path]) => path.toLowerCase()));
	for (const [path] of [...out]) {
		const movie = /^(video)\/([^/]+)\.mpg$/i.exec(path);
		if (!movie || there.has(`${movie[1]}/${movie[2]}.mp4`.toLowerCase())) continue;
		const found = await stat(join(movies, `${movie[2]}.mp4`)).catch(() => null);
		if (found) out.push([`${movie[1]}/${movie[2]}.mp4`, found.size, Math.floor(found.mtimeMs)]);
	}
	return out;
}

const server = createServer(async (request, response) => {
	const refuse = (status) => response.writeHead(status).end();
	try {
		if (request.method !== 'GET' && request.method !== 'HEAD') return refuse(405);
		const path = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
		if (path === '/data/manifest.json') {
			const body = JSON.stringify(await manifest());
			return response.writeHead(200, { 'Content-Type': TYPES['.json'], 'Cache-Control': 'no-store' }).end(body);
		}
		const [root, rest] = path.startsWith('/data/') ? [data, path.slice(6)] : [site, path === '/' ? 'index.html' : path.slice(1)];
		let file = resolve(root, rest);
		if (rest.split(/[\\/]/).includes('..') || !file.startsWith(root + sep)) return refuse(403);
		if (root === data && PROGRAMS.test(file)) return refuse(404);
		// a movie's copy is in the folder of copies
		const copy = root === data && /^video\/([^/\\]+\.mp4)$/i.exec(rest);
		if (copy && !(await stat(file).catch(() => null))) file = join(movies, copy[1]);
		const found = await stat(file);
		if (!found.isFile()) return refuse(404);
		response.writeHead(200, {
			'Content-Type': TYPES[extname(file).toLowerCase()] ?? 'application/octet-stream',
			'Content-Length': found.size,
			// (a rebuilt site must not come from the browser's cache)
			'Cache-Control': 'no-store',
		});
		if (request.method === 'HEAD') return response.end();
		createReadStream(file).pipe(response);
	} catch {
		refuse(404);
	}
});
// (port 0: any free one, and this says which)
server.listen(port, '127.0.0.1', () => console.log(`http://127.0.0.1:${server.address().port}/`));
