// Puts the built site into docs/, which GitHub Pages serves, as in the other ports:
//   node wasm/build.mjs                  (without --test)
//   node wasm/publish.mjs --data <the data folder that is published> --data-root /<its path>/
// The data is not part of the site: the page fetches it from --data-root on the same host, and
// the list of its files is written into the site. The site holds the game's program (built in
// by build.mjs), as the design decided.
// The program (every script and style sheet, the .wasm, the shell) goes into a folder named for what is in it,
// docs/v-<hash>/: the site's CDN keeps .js files ten minutes and not .wasm, so at fixed addresses
// a visitor right after a deploy could get an old script with the new program, which does not
// start. The folder of the publish before stays, for the pages that still point at it.
// --site and --out name other folders than wasm/build/site and docs (the check uses them).
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { notFoundPage } from './not-found.mjs';
import { manifest } from './tools/manifest.mjs';
import { namedFolder } from './tools/private.mjs';

const option = (name) => {
	const at = process.argv.indexOf(name);
	return at > 0 ? process.argv[at + 1] : undefined;
};
const data = option('--data') ?? process.env.FCOP_DATA;
const dataRoot = option('--data-root') ?? process.env.FCOP_DATA_ROOT;
function fail(message) {
	console.error(message);
	process.exit(2);
}
if (!data || !dataRoot) fail('usage: node wasm/publish.mjs --data <data folder> --data-root /<path the data is served at>/');
if (!dataRoot.startsWith('/') || !dataRoot.endsWith('/')) fail('--data-root is a path on the host, starting and ending with /');

const root = fileURLToPath(new URL('..', import.meta.url));
const site = resolve(option('--site') ?? join(root, 'wasm', 'build', 'site'));
const docs = resolve(option('--out') ?? join(root, 'docs'));
if (!existsSync(join(site, 'fcop.js'))) fail('build first: node wasm/build.mjs');
// (what is in docs is replaced: it must be a site published before, or nothing)
if (existsSync(docs) && readdirSync(docs).length && !existsSync(join(docs, '.nojekyll'))) fail(`${docs} holds something other than a published site`);

// every file of the built site, by its path below it
const built = new Map();
for (const entry of readdirSync(site, { recursive: true, withFileTypes: true })) {
	if (!entry.isFile() || entry.name.endsWith('.d.ts')) continue;
	const file = join(entry.parentPath, entry.name);
	const bytes = readFileSync(file);
	if (namedFolder(bytes, root)) fail(`${entry.name} names a folder of this computer: build again with node wasm/build.mjs`);
	built.set(relative(site, file).split(sep).join('/'), bytes);
}
if (/depth_buffer/.test(built.get('fcop.js').toString())) fail('the build has the checks’ hooks: build without --test');

const files = await manifest(resolve(data));
if (!files.some(([path]) => /^fcoplapd\/missions\//i.test(path))) fail(`${data} holds no FCopLAPD/missions`);

built.set('data-root.js', Buffer.from(`// Where the published game's data is, and the list of its files (wasm/publish.mjs).\nexport const DATA_ROOT = '${dataRoot}';\nexport const MANIFEST = 'manifest.json';\n`));
const isProgram = (path) => path.startsWith('shell/') || /\.(js|wasm|css)$/.test(path);
const hash = createHash('sha256');
for (const path of [...built.keys()].filter(isProgram).sort()) hash.update(`${path}\0${built.get(path).length}\0`).update(built.get(path));
const build = `v-${hash.digest('hex').slice(0, 12)}`;

// the folder of the publish before stays as it is, everything else goes
let before;
try {
	const last = JSON.parse(readFileSync(join(docs, 'version.json'), 'utf8'));
	before = last.build === build ? last.before : last.build;
} catch {
	// (none yet)
}
for (const name of existsSync(docs) ? readdirSync(docs) : []) {
	if (name !== before) rmSync(join(docs, name), { recursive: true, force: true });
}

function put(path, bytes) {
	mkdirSync(dirname(join(docs, path)), { recursive: true });
	writeFileSync(join(docs, path), bytes);
}
for (const [path, bytes] of built) put(isProgram(path) ? `${build}/${path}` : path, bytes);
const index = built
	.get('index.html')
	.toString('utf8')
	.replace(/\b(src|href)="([^"]+)"/g, (whole, attribute, path) => (built.has(path) && isProgram(path) ? `${attribute}="${build}/${path}"` : whole));
put('index.html', index);
put('404.html', notFoundPage(index, 'version.json'));
put('version.json', JSON.stringify({ build, before }));
put('manifest.json', JSON.stringify(files));
put('.nojekyll', '');
put('.gitattributes', '# the built site, byte for byte\n** -text\n*.wasm -diff\n');
console.log(`published ${build} and the list of ${files.length} data files into ${docs}`);
