// The folders of the computer that builds, which nothing published may name: they hold the
// user's name. Rust writes source paths into the program (panic messages), so build.mjs has
// them renamed, and publish.mjs refuses a site that still has one.
import { homedir } from 'node:os';
import { join } from 'node:path';

const trimmed = (folder) => folder.replace(/[\\/]+$/, '');

/** [folder, the name it gets in the build], the more specific after the less (the last match wins). */
export function privateFolders(root) {
	const all = [
		[homedir(), 'home'],
		[process.env.CARGO_HOME || join(homedir(), '.cargo'), 'cargo'],
		[process.env.RUSTUP_HOME || join(homedir(), '.rustup'), 'rustup'],
		[process.env.CARGO_TARGET_DIR, 'target'],
		[root, 'fcop'],
	];
	return all.filter(([folder]) => folder).map(([folder, name]) => [trimmed(folder), name]);
}

/** The first of those folders that `bytes` names, with either separator, or undefined. */
export function namedFolder(bytes, root) {
	const text = bytes.toString('latin1').toLowerCase();
	for (const [folder] of privateFolders(root)) {
		const spelled = Buffer.from(folder).toString('latin1').toLowerCase();
		const forms = [spelled.replaceAll('/', '\\'), spelled.replaceAll('\\', '/'), spelled.replaceAll('/', '\\').replaceAll('\\', '\\\\')];
		if (forms.some((form) => text.includes(form))) return folder;
	}
}
