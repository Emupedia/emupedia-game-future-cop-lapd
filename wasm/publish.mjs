// Puts the built site into docs/, which GitHub Pages serves, as in the other ports:
//   node wasm/build.mjs                  (without --test)
//   node wasm/publish.mjs --data <the data folder that is published> --data-root /<its path>/
// The data is not part of the site: the page fetches it from --data-root on the same host, and
// the list of its files is written into the site. The site holds the game's program (built in
// by build.mjs), as the design decided.
import { cpSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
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
const site = join(root, 'wasm', 'build', 'site');
const docs = join(root, 'docs');
if (!existsSync(join(site, 'fcop.js'))) fail('build first: node wasm/build.mjs');
for (const entry of readdirSync(site, { recursive: true, withFileTypes: true })) {
	if (entry.isFile() && namedFolder(readFileSync(join(entry.parentPath, entry.name)), root)) fail(`${entry.name} names a folder of this computer: build again with node wasm/build.mjs`);
}
if (/depth_buffer/.test(readFileSync(join(site, 'fcop.js'), 'utf8'))) fail('the build has the checks’ hooks: build without --test');

const files = await manifest(resolve(data));
if (!files.some(([path]) => /^fcoplapd\/missions\//i.test(path))) fail(`${data} holds no FCopLAPD/missions`);

rmSync(docs, { recursive: true, force: true });
cpSync(site, docs, { recursive: true, filter: (from) => !from.endsWith('.d.ts') });
writeFileSync(join(docs, 'data-root.js'), `// Where the published game's data is, and the list of its files (wasm/publish.mjs).\nexport const DATA_ROOT = '${dataRoot}';\nexport const MANIFEST = 'manifest.json';\n`);
writeFileSync(join(docs, 'manifest.json'), JSON.stringify(files));
writeFileSync(join(docs, '404.html'), notFoundPage(readFileSync(join(docs, 'index.html'), 'utf8'), 'main.js'));
writeFileSync(join(docs, '.nojekyll'), '');
writeFileSync(join(docs, '.gitattributes'), '# the built site, byte for byte\n** -text\n*.wasm -diff\n');
console.log(`published ${files.length} data files' list into ${docs}`);
