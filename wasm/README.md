# Future Cop in the browser

> [!IMPORTANT]
> ## 🤖 Slopcoded with AI, from start to finish
>
> **This whole port was made with AI, from the first line to the last.** The translator that writes the game's code as WebAssembly, the changes it needs in the native code, its tools and
> tests, and every word of the port's documentation were written by an AI (Claude, through Claude Code), with a human giving the directions and trying out the results. It was
> **slopcoded**: it was not written by hand and has not had a human code review. It works in the checks it was given (described below), but read it with that in mind, and do not take
> it for the work of the people who made the game or the native port.
>
> **Not this port's AI work:** the game, and the native Rust port it is built on (future_rust_cop and its authors).

The port is being built in steps; the design and the plans are in `../docs/superpowers/`. So far there is
the translator: there is no page yet.

## The translator

```sh
cargo run --release --features translate --bin translate -- <FCopLAPD.exe> wasm/build/game
node --no-wasm-lazy-compilation wasm/tools/check-module.mjs wasm/build/game
```

It takes the US `FCopLAPD.exe` only, and writes `game.wasm`, `game.json` (table slots and hooked functions),
`report.txt` and `locals.txt`. The output is made from the game: `wasm/build/` is not committed.

## Testing

```sh
cargo test --release --features translate                  # every x86 test run as machine code and as WebAssembly
FCOP_EXE=<FCopLAPD.exe> cargo test --release --features translate --test game -- --ignored   # the whole game, function by function
cargo test --release --features translate --test depth -- --ignored
node --no-wasm-tier-up wasm/tools/depth.mjs <target dir>/tmp/depth   # how deep V8 lets the calls nest
```

`FCOP_MEASURE=1` makes the native game print, when it quits, how deep its calls nested and how far its heap grew.
