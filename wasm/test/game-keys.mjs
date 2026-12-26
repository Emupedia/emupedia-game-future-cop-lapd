// The shell's keys over the game's bindings, the plain logic (made-up state):
//   node wasm/test/game-keys.mjs     (after: git submodule update --init wasm/shell)
import assert from 'node:assert/strict';
import { checkKeysProvider } from '../shell/web/gamekeys.js';
import { createGameKeys } from '../web/game-keys.js';

// the game's defaults: player 1 by virtual key, player 2 none
const keys = [[38, 40, 39, 37, 32, 88, 17, 90, 77, 9, 65, 68, 18, 83, 67], new Array(15).fill(0)];
keys[1][4] = 32; // one key on both players' guns
const calls = [];
const provider = createGameKeys({
	state: () => ({ keys }),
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
provider.reset();
assert.equal(calls.at(-1), 'reset');
// before the game has started there is nothing to show
assert.equal(createGameKeys({ state: () => null, bind() {}, reset() {}, vk: () => 0 }).available(), false);
console.log('game-keys: ok');
