// How deep V8 lets the translated code nest: for each module of tests/depth.rs, the largest
// recursion that returns without a stack overflow, on the page's stack and on a paused (JSPI)
// one. Every try runs in a process of its own: within one process V8 reuses compiled code of
// identical bytes and the numbers mix. Pin the compiler:
//   the first compiler (larger frames; what a function's first calls use):
//     node --no-wasm-tier-up wasm/tools/depth.mjs <target dir>/tmp/depth
//   the optimising compiler (after a function got hot):
//     node --no-liftoff wasm/tools/depth.mjs <target dir>/tmp/depth
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const [dir, ...one] = process.argv.slice(2)
if (!dir) {
	console.error('usage: node [--no-wasm-tier-up | --no-liftoff] depth.mjs <target dir>/tmp/depth')
	process.exit(2)
}
const CPU_AT = 0x3800000, POLL_AT = 0x3801000, COUNTDOWN_AT = 0x3801004, STACK = 0x3000000
const about = pairs => JSON.parse(readFileSync(join(dir, `depth-${pairs}.json`), 'utf8'))

/** recurse(n) once, in this process: prints 'returned' or 'overflow'. */
async function run(pairs, n, mode) {
	const game = about(pairs)
	const memory = new WebAssembly.Memory({ initial: 1024, maximum: 1024 })
	const env = {
		memory,
		__indirect_function_table: new WebAssembly.Table({ element: 'anyfunc', initial: game.slots }),
		rt_poll: new WebAssembly.Global({ value: 'i32', mutable: false }, POLL_AT),
		rt_countdown: new WebAssembly.Global({ value: 'i32', mutable: false }, COUNTDOWN_AT),
	}
	const module = new WebAssembly.Module(readFileSync(join(dir, `depth-${pairs}.wasm`)))
	for (const im of WebAssembly.Module.imports(module)) if (im.kind === 'function') env[im.name] = () => { throw new Error(im.name) }
	const { exports } = new WebAssembly.Instance(module, { env })
	const u32 = new Uint32Array(memory.buffer)
	u32[COUNTDOWN_AT >>> 2] = 0x7fffffff
	let top = STACK - 4
	u32[top >>> 2] = n
	top -= 4
	u32[top >>> 2] = 0x7ffe0000
	u32[(CPU_AT + 16) >>> 2] = top // Cpu::r[ESP]
	try {
		if (mode === 'paused') await WebAssembly.promising(exports.enter)(CPU_AT, game.slot)
		else exports.enter(CPU_AT, game.slot)
	} catch (e) {
		if (!(e instanceof RangeError)) throw e
		return console.log('overflow')
	}
	console.log('returned')
}

const returns = (pairs, n, mode) => execFileSync(process.execPath, [...process.execArgv, fileURLToPath(import.meta.url), dir, pairs, n, mode]).toString().trim() === 'returned'

function deepest(pairs, mode) {
	let low = 0, high = 2
	while (high < 4_000_000 && returns(pairs, high, mode)) { low = high; high *= 2 }
	while (high - low > 1) {
		const mid = (low + high) >>> 1
		if (returns(pairs, mid, mode)) low = mid
		else high = mid
	}
	return low
}

if (one.length) {
	const [pairs, n, mode] = one
	await run(Number(pairs), Number(n), mode)
} else {
	const jspi = typeof WebAssembly.promising === 'function'
	console.log(`node ${process.versions.node}, v8 ${process.versions.v8}, ${process.execArgv.join(' ') || 'default flags'}`)
	console.log('work  locals   page stack   paused stack')
	for (const pairs of [0, 200, 2000]) {
		const direct = deepest(pairs, 'page')
		const paused = jspi ? deepest(pairs, 'paused') : 'no JSPI'
		console.log(`${String(pairs).padStart(4)}  ${String(about(pairs).locals).padStart(6)}  ${String(direct).padStart(11)}  ${String(paused).padStart(13)}`)
	}
}
