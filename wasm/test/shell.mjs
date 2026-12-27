// The Emupedia Shell around the game, in a browser: the bar and its settings, one with the
// game's own screens. (Saved Data: shell-data.mjs; keys and How to play: shell-keys.mjs.)
//   node wasm/test/shell.mjs     (after: node wasm/build.mjs --test)
// FCOP_DATA names your game data (a folder holding FCopLAPD and Video); CHROME the browser.
import assert from 'node:assert/strict';
import { bar, set, kept, openPanel, row } from './bar.mjs';
import { press, pick, preferences, openScreen, leave } from './game.mjs';

const { visit, pages, end } = await bar();
try {
	const p = await visit();
	assert(await p.evaluate(`!!document.querySelector('#stage:not([hidden]) #bar')`), 'the game bar is there');
	assert(await p.evaluate(`!!document.querySelector('.frame > canvas#game')`), 'the game is in the frame');
	const width = await p.evaluate(`document.getElementById('game').getBoundingClientRect().width`);
	assert(width > 1000, `the game fills the window, with the shell's style (${width} px wide)`);
	await openPanel(p);
	assert(await row(p, 'About'), 'About is listed');
	// with the game's shield in it, as the other ports have theirs
	await p.until(`[...document.querySelectorAll('.about-block img.about-logo')].some((i) => i.getAttribute('src') === 'logo.png' && i.naturalWidth > 0)`, 10_000);
	await openPanel(p); // closes it
	await p.click(158, 244); // PREFERENCES, in the game's picture
	await p.until('fcop.dialog()', 10_000);
	await p.key('Escape', 27);
	await p.until('!fcop.dialog()', 10_000);

	// the bar's sound, on the game's output
	await set(p, 'volume', '0', 'input');
	assert.equal(await p.evaluate('fcop.level()'), 0, 'the bar silences the game');
	await set(p, 'volume', '80', 'input');
	assert(Math.abs((await p.evaluate('fcop.level()')) - 0.8) < 0.01, 'and brings it back');
	// Scale 0.5x: a smaller picture, the mouse still on the menu, also after the window changes
	const size = (start) => p.evaluate(`[...document.getElementById('picturesize').options].find((o) => o.textContent.startsWith('${start}')).value`);
	await set(p, 'picturesize', await size('0.5x'));
	const halved = `document.getElementById('game').width < document.getElementById('game').clientWidth * devicePixelRatio * 0.55`;
	await p.until(halved, 5_000);
	await p.resize(1920, 1200);
	await p.sleep(1000);
	assert(await p.evaluate(halved), 'still halved in another window');
	await p.click(158, 244);
	await p.until('fcop.dialog()', 10_000);
	await p.key('Escape', 27);
	await p.until('!fcop.dialog()', 10_000);
	await p.resize(1280, 960);
	await set(p, 'picturesize', await size('1x'));
	await p.until(`document.getElementById('game').width === document.getElementById('game').clientWidth * devicePixelRatio`, 5_000);
	// a screen effect shows a picture
	await p.evaluate(`(() => { const s = document.getElementById('effect'); s.value = [...s.options].find((o) => o.value !== 'off').value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
	await p.until(`!!document.querySelector('.frame > canvas.display')`, 10_000);
	await p.sleep(2000);
	assert((await p.screenshot()).length > 100_000, 'the effect draws the menu, not black');
	await set(p, 'effect', 'off');

	// Preferences without what a page cannot do; "Ok" leaves the frame rate following the screen
	const r = await visit();
	await preferences(r, 'video');
	for (const id of [0x7e03, 0x7e04, 0x7e20]) assert(!(await r.evaluate(`fcop.has(101, ${id})`)), `control ${id.toString(16)} is hidden`);
	assert(await r.evaluate('fcop.has(101, 0x7e21)'), 'Show FPS stays');
	assert(await r.evaluate('fcop.has(101, 0x7e01)'), 'the renderer can be chosen');
	await press(r, 101, 1001); // "Ok"
	await leave(r);
	assert(!(await kept(r, 'registry.txt')).includes('FrameRate'), 'the rate still follows the screen');
	await r.close();

	// the running game's settings, as the page reads and changes them
	const u = await visit();
	const keptHas = (name, text) => `atob(localStorage.getItem('fcop-file:FCopLAPD/${name}') ?? '').includes(${JSON.stringify(text)})`;
	await u.until('fcop.settings.state()', 10_000);
	await u.evaluate('fcop.settings.volume(1, 127)');
	await u.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
	await u.evaluate(`fcop.settings.bind(0, 0, fcop.settings.vk('KeyI'))`);
	await u.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 73`, 5_000);
	await u.until(`/\\bI\\s*$/.test(atob(localStorage.getItem('fcop-file:FCopLAPD/controls.txt') ?? '').split('\\n')[0])`, 5_000);
	await u.evaluate('fcop.settings.reset()');
	await u.until(`JSON.parse(fcop.settings.state()).keys[0][0] === 38`, 5_000);
	await u.close();

	// volumes and frame rate in the panel, one value with the game's own screens
	const w = await visit();
	await set(w, 'vol-music', '50', 'input');
	await w.until(keptHas('registry.txt', 'MusicVolume = dword:00000040'), 5_000);
	await set(w, 'vol-music', '100', 'input');
	await w.until(keptHas('registry.txt', 'MusicVolume = dword:0000007f'), 5_000);
	// the game's own Audio screen moves the bar's slider
	await preferences(w, 'audio');
	await w.click(265, 147); // the left end of Music Volume
	await press(w, 152, 1104); // "Ok"
	await w.until(`Number(document.getElementById('vol-music').value) < 10`, 5_000);
	// Preferences' frame rate shows in the bar
	await w.sleep(800);
	await openScreen(w, 'video');
	await press(w, 101, 0x7e06); // "Frame Rate"
	await w.sleep(800);
	await pick(w, 101, 0x7e06, 0); // "Original"
	await press(w, 101, 1001); // "Ok"
	await leave(w);
	await w.until(`document.getElementById('smooth').value === '0'`, 5_000);
	// and the bar's choice is the game's
	await set(w, 'smooth', '60');
	await w.until(keptHas('registry.txt', 'FrameRate = dword:0000003c'), 5_000);
	await set(w, 'smooth', '0');
	await w.until(keptHas('registry.txt', 'FrameRate = dword:00000000'), 5_000);
	await w.close();
	// a new visit has both
	const again = await visit();
	await again.until(`document.getElementById('smooth').value === '0'`, 5_000);
	await again.until(`Number(document.getElementById('vol-music').value) < 10`, 5_000);
	await again.close();

	// leaving a running game is asked about first
	await p.open('about:blank');
	assert.deepEqual(p.asked, ['beforeunload'], 'the shell asks before the page is left');

	assert.deepEqual(pages.flatMap((page) => page.errors), [], 'no errors in the pages');
	console.log('shell: ok');
} finally {
	await end();
}
