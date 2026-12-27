// Builds the browser version into wasm/build/site:  node wasm/build.mjs [--test]
//
// FCOP_EXE names your FCopLAPD.exe (the US version): its code is translated and built in, so
// what this writes is made from the EXE and is never committed.
// BINARYEN names the folder with wasm-merge (else it is looked for on PATH).
// --test adds the exports that the checks in wasm/test use.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, renameSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { privateFolders } from './tools/private.mjs';

const BINDGEN = '0.2.129'; // the version of the wasm-bindgen crate (wasm/runtime)

const root = fileURLToPath(new URL('..', import.meta.url));
const game = join(root, 'wasm', 'build', 'game');
const site = join(root, 'wasm', 'build', 'site');
const runtime = join(root, 'wasm', 'runtime');
const features = process.argv.includes('--test') ? ['--features', 'web-test'] : [];

function fail(message) {
	console.error(message);
	process.exit(2);
}
if (!process.env.FCOP_EXE) fail('set FCOP_EXE to your FCopLAPD.exe (the US version)');
const exe = resolve(process.env.FCOP_EXE);
const env = { ...process.env, FCOP_EXE: exe, FCOP_GAME_DIR: game };
const run = (command, args, cwd = root) => execFileSync(command, args, { cwd, env, stdio: 'inherit' });
const read = (command, args, cwd = root) => execFileSync(command, args, { cwd, env, maxBuffer: 1 << 28 }).toString().trim();

// the page around the game
const shell = join(root, 'wasm', 'shell', 'web');
if (!existsSync(join(shell, 'canvas-shell.js'))) fail('run git submodule update --init wasm/shell');

const bindgen = read('wasm-bindgen', ['--version']);
if (!bindgen.endsWith(BINDGEN)) fail(`wasm-bindgen ${BINDGEN} is needed, found: ${bindgen}`);
const merge = process.env.BINARYEN ? join(process.env.BINARYEN, 'wasm-merge') : 'wasm-merge';

run('cargo', ['run', '--release', '--features', 'translate', '--bin', 'translate', '--', exe, game]);
// Rust writes source paths into the program: rename the folders of this computer in them. (Given
// with --config, the flags add to those of runtime/.cargo/config.toml; RUSTFLAGS would replace them.)
const remap = privateFolders(root).map(([folder, name]) => `--remap-path-prefix=${folder}=${name}`);
run('cargo', ['build', '--release', ...features, '--config', `target.wasm32-unknown-unknown.rustflags=${JSON.stringify(remap)}`], runtime);
const target = JSON.parse(read('cargo', ['metadata', '--format-version', '1', '--no-deps'], runtime)).target_directory;

rmSync(site, { recursive: true, force: true });
mkdirSync(site, { recursive: true });
// (keeping the linker's exports: the function table is what the game module shares)
run('wasm-bindgen', ['--keep-lld-exports', '--target', 'web', '--out-dir', site, '--out-name', 'fcop', join(target, 'wasm32-unknown-unknown', 'release', 'fcop_web.wasm')]);
// the game's code beside the runtime, as one module: its imports are the runtime's exports
const alone = join(site, 'fcop_bg.wasm');
const merged = join(site, 'merged.wasm');
// (all features to read the inputs, but not the newer import encoding it would then write,
// which browsers do not take)
run(merge, [alone, 'env', join(game, 'game.wasm'), 'game', '-o', merged, '--all-features', '--disable-compact-imports']);
rmSync(alone);
renameSync(merged, alone);
cpSync(join(root, 'wasm', 'web'), site, { recursive: true });
cpSync(shell, join(site, 'shell'), { recursive: true });
// the landing page's face, the launcher's, with its licence
cpSync(join(root, 'launcher', 'assets', 'Orbitron.ttf'), join(site, 'Orbitron.ttf'));
cpSync(join(root, 'launcher', 'assets', 'OFL.txt'), join(site, 'Orbitron-OFL.txt'));
console.log(`built ${site}`);
