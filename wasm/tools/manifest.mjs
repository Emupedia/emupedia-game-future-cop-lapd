// The list of the data files below a game folder (holding FCopLAPD and Video), as the page
// reads it: [path, size, time of last change]. serve.mjs makes it on the fly; publish.mjs
// writes it into the published site.
import { readdir, stat } from 'node:fs/promises';
import { join } from 'node:path';

// the game's program is built into the site; no program is handed out
export const PROGRAMS = /\.(exe|dll)$/i;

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

/** The list for the game folder `data`; `movies`: a folder of H.264 copies listed beside the
 *  movies the data has no copy of. */
export async function manifest(data, movies) {
	const out = [];
	for (const entry of await readdir(data, { withFileTypes: true })) {
		if (entry.isDirectory() && /^(fcoplapd|video)$/i.test(entry.name)) await list(join(data, entry.name), entry.name, out);
	}
	const there = new Set(out.map(([path]) => path.toLowerCase()));
	for (const [path] of movies ? [...out] : []) {
		const movie = /^(video)\/([^/]+)\.mpg$/i.exec(path);
		if (!movie || there.has(`${movie[1]}/${movie[2]}.mp4`.toLowerCase())) continue;
		const found = await stat(join(movies, `${movie[2]}.mp4`)).catch(() => null);
		if (found) out.push([`${movie[1]}/${movie[2]}.mp4`, found.size, Math.floor(found.mtimeMs)]);
	}
	return out;
}
