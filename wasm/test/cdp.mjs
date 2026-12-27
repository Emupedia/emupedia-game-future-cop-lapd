// A small Chrome driver over the DevTools protocol, without dependencies, for the checks:
// headless (no window), muted, with a temporary folder of its own for the profile and Chrome's
// temporary files, removed after. CHROME names the browser, else the usual places are tried.
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';

const { ProgramFiles, LOCALAPPDATA } = process.env;
const PLACES = [
	process.env.CHROME,
	ProgramFiles && join(ProgramFiles, 'Google/Chrome/Application/chrome.exe'),
	LOCALAPPDATA && join(LOCALAPPDATA, 'Google/Chrome/Application/chrome.exe'),
	process.env['ProgramFiles(x86)'] && join(process.env['ProgramFiles(x86)'], 'Microsoft/Edge/Application/msedge.exe'),
	'/usr/bin/google-chrome',
	'/usr/bin/chromium',
	'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Where a check's time goes, when FCOP_TIMING names a folder: <folder>/<check>.json, the time of
// every line that waited a fixed time (sleep), for something (wait), held a key or a button
// (key, click) or took a picture (shot). The line is the check's own, and the helper's between.
const TIMING = process.env.FCOP_TIMING;
const spent = {};
function timed(kind, run) {
	if (!TIMING) return run();
	const where = new Error().stack.split('\n').map((l) => /([\w-]+\.mjs):(\d+)/.exec(l)).filter((m) => m && m[1] !== 'cdp.mjs').slice(0, 2).map((m) => `${m[1]}:${m[2]}`).join(' < ');
	const from = Date.now();
	return run().finally(() => {
		const line = (spent[`${kind} ${where}`] ??= { ms: 0, times: 0 });
		line.ms += Date.now() - from;
		line.times++;
	});
}

// The browser's pointer lock takes the computer's own mouse even when the browser is hidden (on
// Windows it moves and holds the real cursor), and its keyboard lock its keys. No check may: every
// page gets this stand-in before its own code. It behaves as the real one does for the page: the
// locked element is told, and gets the mouse wherever it is (mouse-safety.mjs checks it).
const STAND_IN_LOCK = `(() => {
	let locked = null;
	const told = () => setTimeout(() => document.dispatchEvent(new Event('pointerlockchange')));
	Object.defineProperty(Document.prototype, 'pointerLockElement', { configurable: true, get: () => locked });
	Element.prototype.requestPointerLock = function requestPointerLock() { locked = this; told(); return Promise.resolve(); };
	Document.prototype.exitPointerLock = function exitPointerLock() { if (locked) { locked = null; told(); } };
	if (globalThis.Keyboard) Keyboard.prototype.lock = function lock() { return Promise.resolve(); };
	for (const type of ['mousemove', 'mousedown', 'mouseup']) {
		addEventListener(type, (e) => {
			if (!locked || e.target === locked || !e.isTrusted) return;
			e.stopImmediatePropagation();
			e.preventDefault();
			const { clientX, clientY, button, buttons, movementX, movementY } = e;
			locked.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button, buttons, movementX, movementY }));
		}, true);
	}
})()`;

/** `args`: more switches; `log`: called with what the browser writes to its error output. */
export async function launch({ args: more = [], log: onLog } = {}) {
	const launched = Date.now();
	const exe = PLACES.find((p) => p && existsSync(p));
	if (!exe) throw new Error('no Chrome or Edge found: set CHROME');
	const temp = await mkdtemp(join(tmpdir(), 'fcop-chrome-'));
	const args = ['--headless=new', '--mute-audio', '--no-first-run', '--no-default-browser-check', `--user-data-dir=${join(temp, 'profile')}`, '--remote-debugging-port=0', ...more, 'about:blank'];
	const child = spawn(exe, args, { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, TEMP: temp, TMP: temp, TMPDIR: temp } });
	const exited = new Promise((r) => child.once('exit', r));
	// (read whether or not anyone wants it: a full pipe would stop the browser)
	child.stdout.on('data', (data) => onLog?.(String(data)));
	let endpoint;
	let socket;
	try {
		endpoint = await new Promise((resolve, reject) => {
			let log = '';
			child.stderr.on('data', (data) => {
				onLog?.(String(data));
				log += data;
				const found = log.match(/DevTools listening on (ws:\S+)/);
				if (found) resolve(found[1]);
			});
			child.once('exit', () => reject(new Error(`the browser ended: ${log}`)));
		});
		socket = new WebSocket(endpoint);
		await new Promise((resolve, reject) => {
			socket.onopen = resolve;
			socket.onerror = reject;
		});
	} catch (error) {
		// (a browser that does not start must not leave its folder behind)
		child.kill();
		await rm(temp, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
		throw error;
	}
	let last = 0;
	const answers = new Map();
	const listeners = new Map(); // session -> handler of its events
	socket.onmessage = ({ data }) => {
		const message = JSON.parse(data);
		if (message.id) {
			if (!answers.has(message.id)) return; // (answered too late)
			const { resolve, reject } = answers.get(message.id);
			answers.delete(message.id);
			if (message.error) reject(new Error(`${message.error.message} ${message.error.data ?? ''}`));
			else resolve(message.result);
		} else {
			listeners.get(message.sessionId)?.(message.method, message.params);
		}
	};
	// (a call the browser never answers, as a picture of a tab it does not draw, fails by name
	// rather than holding the check until its time is up)
	const send = (method, params = {}, sessionId) =>
		new Promise((resolve, reject) => {
			const id = ++last;
			const limit = setTimeout(() => {
				answers.delete(id);
				reject(new Error(`the browser did not answer ${method} within 60 s`));
			}, 60_000);
			const done = (settle) => (value) => {
				clearTimeout(limit);
				settle(value);
			};
			answers.set(id, { resolve: done(resolve), reject: done(reject) });
			socket.send(JSON.stringify({ id, method, params, sessionId }));
		});

	async function page({ before } = {}) {
		const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
		const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
		const to = (method, params) => send(method, params, sessionId);
		const errors = [];
		const logged = []; // what the console was told, and the browser's own warnings
		const asked = []; // the dialogs the page opened, by type
		listeners.set(sessionId, (method, params) => {
			if (method === 'Page.javascriptDialogOpening') {
				asked.push(params.type);
				// leaving is let happen; anything else is answered no, and is a fault
				const leaving = params.type === 'beforeunload';
				if (!leaving) errors.push(`dialog: ${params.message}`);
				to('Page.handleJavaScriptDialog', { accept: leaving });
			}
			if (method === 'Runtime.exceptionThrown') errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
			if (method === 'Runtime.consoleAPICalled' && params.type === 'error') errors.push(params.args.map((a) => a.value ?? a.description).join(' '));
			if (method === 'Runtime.consoleAPICalled') logged.push(params.args.map((a) => a.value ?? a.description).join(' '));
			if (method === 'Log.entryAdded') logged.push(params.entry.text);
			if (method === 'Log.entryAdded' && params.entry.level === 'error') errors.push(`${params.entry.text} ${params.entry.url ?? ''}`);
			if (method === 'Inspector.targetCrashed') errors.push('the page crashed');
		});
		await to('Inspector.enable');
		await to('Page.enable');
		await to('Runtime.enable');
		await to('Log.enable');
		await to('Page.addScriptToEvaluateOnNewDocument', { source: STAND_IN_LOCK });
		if (before) await to('Page.addScriptToEvaluateOnNewDocument', { source: before });
		const { windowId } = await send('Browser.getWindowForTarget', { targetId });
		const evaluate = async (expression) => {
			const { result, exceptionDetails } = await to('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
			if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
			return result.value;
		};
		const until = async (expression, ms) => {
			const end = Date.now() + ms;
			for (;;) {
				if (await evaluate(expression).catch(() => false)) return;
				if (Date.now() > end) throw new Error(`not within ${ms} ms: ${expression}\npage errors: ${errors.join('\n')}`);
				await sleep(100);
			}
		};
		/** Where a point of the 640x480 picture is: it is shown as large as fits, and centred. */
		const onPage = async (x, y) => {
			// (the canvas may be anywhere in the page: inside the shell's frame)
			const [left, top, w, h] = await evaluate('(({ left, top, width, height }) => [left, top, width, height])(document.getElementById("game").getBoundingClientRect())');
			const s = Math.min(w / 640, h / 480);
			return { x: left + (w - 640 * s) / 2 + x * s, y: top + (h - 480 * s) / 2 + y * s };
		};
		const mouse = async (type, x, y, button = 'none') => to('Input.dispatchMouseEvent', { type, ...(await onPage(x, y)), button, clickCount: button === 'none' ? 0 : 1 });
		return {
			errors,
			logged,
			asked,
			evaluate,
			until: (expression, ms) => timed('wait', () => until(expression, ms)),
			sleep: (ms) => timed('sleep', () => sleep(ms)),
			open: (url) => to('Page.navigate', { url }),
			/** The tab closed, its memory given back; what it collected stays readable. */
			close: () => send('Target.closeTarget', { targetId }),
			/** Any other command of the protocol, to this page. */
			command: (method, params) => to(method, params),
			resize: (width, height, scale = 1) => to('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false }),
			mouseToFrame: (x, y) => mouse('mouseMoved', x, y),
			/** The pointer moved to (x, y) of the page itself. */
			hover: (x, y) => to('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }),
			/** A left click at (x, y) of the page itself, the button held a moment. */
			tap: (x, y) => timed('click', async () => {
				await to('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
				await sleep(100);
				await to('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
			}),
			/** A right click on a point of the picture. */
			rightClick: (x, y) => timed('click', async () => {
				await mouse('mouseMoved', x, y);
				await mouse('mousePressed', x, y, 'right');
				await sleep(100);
				await mouse('mouseReleased', x, y, 'right');
			}),
			/** A left click on a point of the picture, the button held a moment. */
			click: (x, y) => timed('click', async () => {
				await mouse('mouseMoved', x, y);
				await mouse('mousePressed', x, y, 'left');
				await sleep(100);
				await mouse('mouseReleased', x, y, 'left');
			}),
			/** Press and let go of a key, held `ms`: `code` as KeyboardEvent.code, with its Windows key code. */
			key: (code, windowsVirtualKeyCode, key = code, ms = 100) => timed('key', async () => {
				await to('Input.dispatchKeyEvent', { type: 'keyDown', code, key, windowsVirtualKeyCode });
				await sleep(ms);
				await to('Input.dispatchKeyEvent', { type: 'keyUp', code, key, windowsVirtualKeyCode });
			}),
			screenshot: () => timed('shot', async () => (await to('Page.captureScreenshot', { format: 'png' })).data),
			minimize: () => send('Browser.setWindowBounds', { windowId, bounds: { windowState: 'minimized' } }),
			restore: () => send('Browser.setWindowBounds', { windowId, bounds: { windowState: 'normal' } }),
		};
	}

	return {
		page,
		/** The browser's processes: [{ type, id, cpuTime }]. */
		processes: async () => (await send('SystemInfo.getProcessInfo')).processInfo,
		async close() {
			if (TIMING) {
				const lines = Object.entries(spent).sort((a, b) => b[1].ms - a[1].ms).map(([line, { ms, times }]) => ({ line, ms, times }));
				await writeFile(join(TIMING, `${basename(process.argv[1], '.mjs')}.json`), JSON.stringify({ total: Date.now() - launched, lines }, null, '\t'));
			}
			await send('Browser.close').catch(() => child.kill());
			await exited;
			socket.close();
			await rm(temp, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
		},
	};
}
