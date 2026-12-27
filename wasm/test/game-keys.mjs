// The shell's keys over the game's bindings, the plain logic (made-up state):
//   node wasm/test/game-keys.mjs     (after: git submodule update --init wasm/shell)
import assert from 'node:assert/strict';
import { checkKeysProvider } from '../shell/web/gamekeys.js';
import { createGameKeys } from '../web/game-keys.js';

// the game's defaults: player 1 by virtual key, player 2 none
const keys = [[38, 40, 39, 37, 32, 88, 17, 90, 77, 9, 65, 68, 18, 83, 67], new Array(15).fill(0)];
keys[1][4] = 32; // one key on both players' guns
const calls = [];
const buttons = [4, -1, 22, -1, -1]; // left: player 1's gun; middle: player 2's jump
const provider = createGameKeys({
	state: () => ({ keys, mouse: buttons }),
	bindMouse: (...a) => calls.push(['mouse', ...a]),
	bind: (...a) => calls.push(a),
	reset: () => calls.push('reset'),
	vk: (code) => ({ KeyI: 73, ArrowUp: 38 })[code] ?? 0,
});
checkKeysProvider(provider);
assert.equal(provider.read()['38'], 'p1.forward');
assert.equal(provider.read()['32'], 'p1.gun', 'shown once');
assert.deepEqual(provider.fromEvent({ code: 'KeyI' }), { key: '73' });
assert(provider.fromEvent({ code: 'IntlYen' }).refused);
provider.bind('73', 'p2.jump');
assert.deepEqual(calls.at(-1), [1, 7, 73]);
provider.bind('38', null);
assert.deepEqual(calls.at(-1), [0, 0, 0]);
assert.equal(provider.label('38'), 'Up arrow');
assert.equal(provider.code('38'), 'ArrowUp');
assert.deepEqual(provider.mouse.buttons.map((b) => b.key), ['1', '2', '4', '5', '6']);
assert.equal(provider.label('2'), 'Right button');
// the buttons do actions beside the keys: the game's bar lists and draws them
assert.equal(provider.read()['1'], 'p1.gun');
assert.equal(provider.read()['4'], 'p2.jump');
assert.equal(provider.read()['2'], undefined);
assert.equal(provider.read()['32'], 'p1.gun', 'the key stays');
provider.bind('2', 'p1.heavy');
assert.deepEqual(calls.at(-1), ['mouse', 1, 12]);
provider.bind('1', null);
assert.deepEqual(calls.at(-1), ['mouse', 0, -1]);
provider.reset();
assert.equal(calls.at(-1), 'reset');
// the shell binds the new key first, then frees the old one (bar.js, writeGameKeys): a key another
// action shares stays there. (This made-up game binds as the game does: the key leaves the others)
const shared = [keys[0].slice(), keys[1].slice()];
const game = createGameKeys({
	state: () => ({ keys: shared, mouse: [-1, -1, -1, -1, -1] }),
	bind: (p, a, key) => {
		if (key) for (const player of shared) player.forEach((v, i) => v === key && (player[i] = 0));
		shared[p][a] = key;
	},
	reset() {},
	vk: () => 0,
});
game.bind('73', 'p1.gun');
game.bind('32', null);
assert.equal(shared[0][4], 73);
assert.equal(shared[1][4], 32, "player 2's gun keeps its key");
game.bind('73', null); // "Leave this key empty"
assert.equal(shared[0][4], 0);
// before the game has started there is nothing to show
assert.equal(createGameKeys({ state: () => null, bind() {}, reset() {}, vk: () => 0 }).available(), false);
console.log('game-keys: ok');
