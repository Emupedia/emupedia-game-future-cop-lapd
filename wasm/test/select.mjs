// Which tests a change calls for. Each rule names files and what looks at them; the first rule
// a file matches decides. A file no rule knows calls for everything, so a new part of the port
// is tested whole until it has a rule of its own.

/** The checks in a browser, the quickest first. */
export const BROWSER = ['mouse-safety', 'landing', 'music', 'context-lost', 'video', 'shell-data', 'saves', 'capture', 'pause', 'shell-keys', 'effects', 'mission', 'menu', 'shell', 'sw-raster', 'highlight', 'renderer'];
/** The checks that need neither a browser nor a build. */
export const NODE = ['selection', 'runner', 'game-keys', 'saved-data', 'landing-art', 'publishing', 'movies'];
/** Node checks of the built site. */
export const SITE = ['boot', 'threads', 'files'];

const ALL = { checks: [...NODE, ...SITE, ...BROWSER], lib: true, suites: ['*'], build: true };
/** A part of the game both builds have: its checks, the unit tests, the browser's rules. */
const part = (checks, suites = []) => ({ checks, lib: true, suites: ['web_rules', ...suites], build: true });
/** Files of the page: copied into the site by the build. */
const page = (...checks) => ({ checks, build: true });
const GRAPHICS = ['effects', 'renderer', 'pause', 'highlight', 'context-lost', 'mission'];
const DIALOGS = ['pause', 'menu', 'shell', 'shell-data', 'capture', 'saves', 'renderer', 'music', 'highlight'];
const BAR = ['shell', 'shell-data', 'shell-keys'];

const RULES = [
	// words, pictures, what CI runs, and the published site (published.mjs, after publishing)
	[/\.md$|^assets\/screenshots\/|^\.github\/|^\.claude\/|^docs\/|^LICENSE|^\.gitignore$/, {}],
	// the checks
	[/^wasm\/test\/(game|cdp)\.mjs$/, { checks: BROWSER }],
	[/^wasm\/test\/bar\.mjs$/, { checks: BAR }],
	[/^wasm\/test\/run\.mjs$/, { checks: ['runner'] }],
	[/^wasm\/test\/select(ion)?\.mjs$/, { checks: ['selection'] }],
	[/^wasm\/test\/published\.mjs$/, {}],
	[/^wasm\/test\/([\w-]+)\.mjs$/, ([, name]) => ({ checks: [name], build: false })],
	// the Rust tests
	[/^tests\/common\//, { suites: ['*'] }],
	[/^tests\/([\w-]+)\.rs$/, ([, name]) => ({ suites: [name] })],
	// the recompiler and what everything is built with
	[/^(Cargo\.(toml|lock)$|build\.rs$|data\/|wasm\/build\.mjs$|src\/(lift|translate|jit|rt|smc|discover|image|ver|lib|main|start)(\.rs$|\/)|src\/bin\/translate)/, ALL],
	// the page
	[/^wasm\/(web\/landing|tools\/landing-art\.mjs$)/, page('landing', 'landing-art')],
	[/^wasm\/web\/mouse\.js$/, page('capture', 'mouse-safety')],
	[/^wasm\/web\/game-keys\.js$/, page('game-keys', 'shell-keys')],
	[/^wasm\/web\/saved-data\.js$/, page('saved-data', 'shell-data')],
	[/^wasm\/(web\/shell-config\.js$|shell(\/|$))/, page(...BAR, 'capture', 'renderer', 'game-keys')],
	[/^wasm\/web\/files\.js$/, page('files', ...BROWSER)],
	[/^wasm\/web\/sched\.js$/, page('threads', ...BROWSER)],
	[/^wasm\/(web\/|runtime\/|tools\/serve\.mjs$)/, page(...SITE, ...BROWSER)],
	[/^wasm\/publish\.mjs$/, { checks: ['publishing'] }],
	[/^wasm\/tools\/movies\.mjs$/, { checks: ['movies', 'video'] }],
	[/^wasm\/tools\/depth\.mjs$/, {}],
	// parts of the game
	[/^src\/platform\/dialog\//, part(DIALOGS)],
	[/^src\/platform\/sw_(raster|walk)\.rs$/, part(['sw-raster', 'renderer'])],
	[/^src\/platform\/ddraw\.rs$/, part(['renderer', 'sw-raster', 'menu'])],
	// (gl shows the menu's and the movies' pictures too)
	[/^src\/platform\/gl\.rs$/, part([...GRAPHICS, 'menu', 'video'])],
	[/^src\/platform\/(glide|walk|walker|terrain|zbuffer|ao|lights|shadows|bloom|heat|tonemap|effects|anim|wide|light|hd|gpu)\.rs$/, part(GRAPHICS)],
	[/^src\/platform\/highlight\.rs$/, part(['highlight'])],
	[/^src\/(platform\/menumusic|ps1)\.rs$/, part(['music'])],
	[/^src\/platform\/dsound\.rs$/, part(['music', 'menu', 'video', 'mission'])],
	[/^src\/(platform\/dshow\.rs$|mpeg\/)/, part(['video'])],
	[/^src\/mission\.rs$/, part(['music', 'effects', 'renderer'])],
	[/^src\/platform\/shell\.rs$/, part([...BAR, 'capture', 'renderer'])],
	[/^src\/platform\/(savestate|autosave)\.rs$/, part(['saves'])],
	[/^src\/platform\/advapi32\.rs$/, part(['saves', 'shell', 'shell-data', 'renderer'])],
	[/^src\/platform\/mouse\.rs$/, part(['capture', 'pause', 'menu', 'shell-keys'])],
	[/^src\/platform\/(gamepad|dinput|menupad|transform|rumble)\.rs$/, part(['pause', 'menu', 'capture', 'shell-keys'])],
	[/^src\/platform\/(stats|fps|framelog)\.rs$/, part(['menu', 'mission', 'shell', 'shell-keys'], ['web_rate'])],
	[/^src\/platform\/misc\.rs$/, part(BROWSER, ['web_timers'])],
	[/^src\/host\//, part(BROWSER, ['sched', 'tree', 'web_timers'])],
	// the computer's own build and tools only: no browser sees them
	[/^(src\/platform\/(window|dualsense|record|sample|splash|icon|dplay|android_pad|touchpad|alternative_menu|progress_stats)\.rs$|src\/(launcher|setup|iso|icon|splash|android|export|sounds)\.rs$|launcher\/|android\/|tools\/|assets\/)/, { lib: true }],
	[/^src\/platform\//, part(BROWSER)],
];

/** The tests `files` (paths from the repository's root, with /) call for:
 *  { checks, lib (the unit tests), suites (Rust test files, "*" all), build, why } */
export function affected(files) {
	const out = { checks: new Set(), lib: false, suites: new Set(), build: false, why: {} };
	for (const file of files) {
		let rule = ALL;
		for (const [pattern, what] of RULES) {
			const match = pattern.exec(file);
			if (match) {
				rule = typeof what === 'function' ? what(match) : what;
				break;
			}
		}
		for (const name of rule.checks ?? []) {
			out.checks.add(name);
			out.why[name] ??= file;
		}
		for (const suite of rule.suites ?? []) out.suites.add(suite);
		out.lib ||= !!rule.lib;
		out.build ||= !!rule.build;
	}
	return out;
}

/** The Rust tests `r` (of `affected`) calls for, one by one: "lib" and "suite:<file>", of the
 *  test files `suites`. */
export const rustTests = (r, suites) => [...(r.lib ? ['lib'] : []), ...suites.filter((s) => r.suites.has('*') || r.suites.has(s)).map((s) => `suite:${s}`)];

/** Of `names`, those not passed on what they cover as it is now (`passed` and `now`: a
 *  fingerprint a name). */
export const fresh = (names, passed, now) => names.filter((name) => passed[name] === undefined || passed[name] !== now[name]);
