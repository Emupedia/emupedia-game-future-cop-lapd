// Checks that V8 (Node) takes the translator's output: compiles game.wasm and instantiates it
// with a stand-in memory, table and imports, and looks for every slot in the table. Nothing
// in it is run.  node wasm/tools/check-module.mjs <out dir of `translate`>
// With --no-wasm-lazy-compilation every function is compiled up front.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const dir = process.argv[2]
if (!dir) {
	console.error('usage: node check-module.mjs <dir with game.wasm and game.json>')
	process.exit(2)
}
const bytes = readFileSync(join(dir, 'game.wasm'))
const game = JSON.parse(readFileSync(join(dir, 'game.json'), 'utf8'))

let at = performance.now()
const module = new WebAssembly.Module(bytes)
const compiled = performance.now() - at

const env = {
	memory: new WebAssembly.Memory({ initial: 1 }),
	__indirect_function_table: new WebAssembly.Table({ element: 'anyfunc', initial: game.foreign + 1 }),
	rt_poll: new WebAssembly.Global({ value: 'i32', mutable: false }, 16),
	rt_countdown: new WebAssembly.Global({ value: 'i32', mutable: false }, 20),
}
for (const im of WebAssembly.Module.imports(module)) {
	if (im.kind === 'function') env[im.name] = () => { throw new Error(`${im.name} called: nothing here runs`) }
}
new WebAssembly.Instance(module, { env })

const missing = Object.values(game.slots).concat(game.hooked.map(h => h[1]), game.foreign).filter(slot => env.__indirect_function_table.get(slot) === null)
if (missing.length) {
	console.error(`empty table slots: ${missing.slice(0, 10).join(' ')}`)
	process.exit(1)
}
console.log(`${(bytes.length / 1e6).toFixed(1)} MB, ${Object.keys(game.slots).length} functions, ${game.hooked.length} hooked, compiled in ${(compiled / 1000).toFixed(2)} s: ok`)
