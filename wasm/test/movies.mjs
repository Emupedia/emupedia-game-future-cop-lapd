// The movies' H.264 copies (wasm/tools/movies.mjs) and the server offering them:
//   node wasm/test/movies.mjs
// A made-up movie in a temporary folder; needs ffmpeg and ffprobe (FFMPEG, FFPROBE or PATH).
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, stat, utimes } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ffmpeg = process.env.FFMPEG ?? 'ffmpeg';
const ffprobe = process.env.FFPROBE ?? 'ffprobe';
const tool = fileURLToPath(new URL('../tools/movies.mjs', import.meta.url));
const temp = await mkdtemp(join(tmpdir(), 'fcop-movies-'));
let server;
try {
	const data = join(temp, 'data');
	const out = join(temp, 'out');
	await mkdir(join(data, 'Video'), { recursive: true });
	const movie = join(data, 'Video', 'Test.MPG');
	execFileSync(ffmpeg, ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc=size=320x192:rate=30:duration=1', '-f', 'lavfi', '-i', 'sine=duration=1', '-c:v', 'mpeg1video', '-c:a', 'mp2', '-f', 'mpeg', movie]);
	const convert = () => execFileSync(process.execPath, [tool, '--data', data, '--out', out], { stdio: ['ignore', 'ignore', 'inherit'] });
	convert();
	const copy = join(out, 'Test.mp4');
	const streams = String(execFileSync(ffprobe, ['-v', 'error', '-show_entries', 'stream=codec_name', '-of', 'csv=p=0', copy])).trim().split(/\s+/);
	assert.deepEqual(streams, ['h264', 'aac']);
	// a copy already made stays; a movie changed since is copied again
	const made = (await stat(copy)).mtimeMs;
	convert();
	assert.equal((await stat(copy)).mtimeMs, made, 'not made again');
	const later = new Date(made + 60_000);
	await utimes(movie, later, later);
	convert();
	assert((await stat(copy)).mtimeMs !== made, 'made again');

	// the server lists the copy beside its movie and serves it
	server = spawn(process.execPath, [fileURLToPath(new URL('../tools/serve.mjs', import.meta.url)), '--data', data, '--movies', out, '--port', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
	const url = await new Promise((resolve) => server.stdout.once('data', (line) => resolve(String(line).trim())));
	const listed = (await (await fetch(`${url}data/manifest.json`)).json()).map(([path]) => path).sort();
	assert.deepEqual(listed, ['Video/Test.MPG', 'Video/Test.mp4']);
	const served = await fetch(`${url}data/Video/Test.mp4`);
	assert.equal(served.status, 200);
	assert.equal(served.headers.get('content-type'), 'video/mp4');
	assert(Buffer.from(await served.arrayBuffer()).equals(await readFile(copy)), 'the copy');
	console.log('movies: ok');
} finally {
	server?.kill();
	await rm(temp, { recursive: true, force: true });
}
