// Makes H.264 copies of the game's movies, which the browser build plays with the browser's own
// player: about half the size, with no visible difference (x264, CRF 18; sound AAC).
//   node wasm/tools/movies.mjs --data <folder holding FCopLAPD and Video> [--out wasm/build/movies]
// Needs ffmpeg (FFMPEG names it, else it is on PATH). A copy newer than its movie stays. The
// copies are made from your game's files: never share or commit them.
import { execFile } from 'node:child_process';
import { mkdir, readdir, rename, rm, stat } from 'node:fs/promises';
import { availableParallelism } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const option = (name) => {
	const at = process.argv.indexOf(name);
	return at > 0 ? process.argv[at + 1] : undefined;
};
const data = option('--data') ?? process.env.FCOP_DATA;
if (!data) {
	console.error('usage: node movies.mjs --data <folder holding FCopLAPD and Video> [--out <folder>]');
	process.exit(2);
}
const out = resolve(option('--out') ?? fileURLToPath(new URL('../build/movies', import.meta.url)));
const videos = join(data, (await readdir(data)).find((name) => /^video$/i.test(name)) ?? 'Video');
const ffmpeg = process.env.FFMPEG ?? 'ffmpeg';
// (half the machine: it is someone's, not a server)
const threads = String(Math.max(1, Math.floor(availableParallelism() / 2)));
const changed = (path) => stat(path).then((found) => found.mtimeMs, () => 0);

await mkdir(out, { recursive: true });
for (const name of (await readdir(videos)).filter((name) => /\.mpg$/i.test(name)).sort()) {
	const from = join(videos, name);
	const to = join(out, name.replace(/\.mpg$/i, '.mp4'));
	if ((await changed(to)) >= (await changed(from))) continue;
	// (made under another name first: a stopped run must not leave half a copy)
	const part = `${to}.part`;
	const args = ['-v', 'error', '-y', '-i', from, '-c:v', 'libx264', '-preset', 'slow', '-crf', '18', '-pix_fmt', 'yuv420p'];
	// (every frame as it is: the movies' headers say 60 a second, they hold 30)
	args.push('-fps_mode', 'passthrough', '-c:a', 'aac', '-b:a', '160k', '-movflags', '+faststart', '-threads', threads, '-f', 'mp4', part);
	try {
		await promisify(execFile)(ffmpeg, args);
		await rename(part, to);
	} catch (error) {
		await rm(part, { force: true });
		console.error(error.code === 'ENOENT' ? `${ffmpeg} is not there: install ffmpeg, or name it in FFMPEG` : `${name}: ${error.stderr || error.message}`);
		process.exit(1);
	}
	console.log(to);
}
