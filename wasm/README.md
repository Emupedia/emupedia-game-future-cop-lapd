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

The port is being built in steps; the design and the plans are in `docs/superpowers/`. So far the game
runs in the browser: its movies (Space skips one), the menu with mouse and keyboard, missions, and sound,
with the data files fetched as the game reads them. The page waits for a click or a key before it starts,
as browsers let no sound out before one. The menu has its music (each track's mission file fetched when it
first plays). Preferences choose the renderer too: Software or WebGL2 (the game's 3D renderer), taken at the
next load. A click on a mission captures the mouse (as the bar's Capture mouse does anywhere; Esc frees it):
moving it turns you (Preferences and the bar's Mouse controls say how far), and the menus keep a pointer of
the page's while it is captured (`web/mouse.js`, checked by `test/capture.mjs`). Not yet: gamepads.

Around the game is the [Emupedia Shell](https://github.com/Emupedia/emupedia-shell)'s game bar and settings
panel, as in the other ports: volume, fullscreen, aspect ratio, screen effects, the game's own volumes and
frame rate, redefining the keys, How to play, and Saved Data (export, import and forget). The bar's volumes,
frame rate and keys are the game's own settings, one value with its Preferences. In the browser Preferences
leave out what a page cannot do (fullscreen, V-Sync, a resolution of its own): the bar has these.

Quit in the menu goes back to the page before the game (it is loaded anew).

Saved games, settings and key bindings are there on your next visit: the browser keeps what the game writes,
for the page's address (clearing the site's data removes it). A kept file is used instead of the server's of
the same name.

The frame rate starts at your screen's (the game's own 37.5 on screens slower than 60 Hz).

## Building and playing it

Needed: your US `FCopLAPD.exe` and game data (a folder holding `FCopLAPD/` and `Video/`), Rust with the
`wasm32-unknown-unknown` target, Node 24, `wasm-bindgen-cli` 0.2.129 and binaryen 133 or newer
(`wasm-merge`, on `PATH` or in the folder `BINARYEN` names).

```sh
git submodule update --init wasm/shell            # the Emupedia Shell
FCOP_EXE=<FCopLAPD.exe> node wasm/build.mjs       # builds wasm/build/site
node wasm/tools/serve.mjs --data <game folder>    # then open http://127.0.0.1:8410/
```

Chrome or Edge 137 or newer. The built site contains the game's program, so `wasm/build/` is not
committed (only the published copy in `docs/` is). It also carries the Emupedia Shell, which is under the GPL (version 2 or later); this project
is MIT. The server only reads your folder and listens on this computer only.

## Publishing

```sh
FCOP_EXE=<FCopLAPD.exe> node wasm/build.mjs       # without --test
node wasm/publish.mjs --data <the published game data> --data-root /<its path>/
FCOP_DATA=<the published game data> node wasm/test/published.mjs
```

`publish.mjs` writes the site into `docs/`, which GitHub Pages serves: the page, the game's program, the list of
the data files and `404.html`. Every script, the `.wasm` and the shell go into a folder named for what is in it
(`docs/v-<hash>/`), so that a deploy never hands out an old script with a new program (the site's CDN keeps
`.js` files for ten minutes); the folder of the publish before stays, for pages that still point at it
(`node wasm/test/publishing.mjs` checks this with a made-up site). The game data is not in it: the page fetches it from `--data-root` on the same
host. (In Git Bash put `MSYS_NO_PATHCONV=1` before the command, or the path is turned into a Windows one.) The
list carries each file's size and time, so publish again when the data changes. The build renames the folders
of the computer that builds in the paths Rust writes into the program, and a site that still names one is
refused.

## Smaller movies

`node wasm/tools/movies.mjs --data <folder holding FCopLAPD and Video>` makes H.264 copies of the game's
movies in `build/movies` (needs ffmpeg): about half the size, with no visible difference. The server then
offers them and the browser plays them with its own player, without downloading the originals. A movie
without a copy plays as the original. The copies are made from your game's files: never share or commit
them.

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

The built site, with the exports the checks use (`node wasm/test/run.mjs [name ...]` runs the browser checks
one after another, never two at once, and stops at the first failure (`FCOP_KEEP_GOING=1` goes on), and
`node wasm/test/runner.mjs` checks it with made-up checks):

```sh
node wasm/build.mjs --test                            # (FCOP_EXE as above)
node --experimental-wasm-jspi wasm/test/boot.mjs      # loads and calls the translated game
node --experimental-wasm-jspi wasm/test/threads.mjs   # paused threads; the clock while hidden
node --experimental-wasm-jspi wasm/test/files.mjs     # fetching, writing and keeping files (made-up data)
node wasm/test/movies.mjs                             # the movies' copies and serving them (made-up movie, ffmpeg)
FCOP_DATA=<game folder> node wasm/test/menu.mjs       # the menu, in a hidden, muted Chrome (CHROME names it; ffmpeg)
FCOP_DATA=<game folder> node wasm/test/saves.mjs      # a saved game and the settings are there on the next visit
FCOP_DATA=<game folder> node wasm/test/shell.mjs      # the shell's bar and panel around the game
FCOP_DATA=<game folder> node wasm/test/effects.mjs    # each graphics effect of Advanced Graphics, in a mission
FCOP_DATA=<game folder> node wasm/test/highlight.mjs  # what the Action button would work on is lit
node wasm/test/saved-data.mjs                         # export and import, the plain logic (made-up data)
node wasm/test/game-keys.mjs                          # the bar's keys over the game's bindings (made-up data)
```

`FCOP_MEASURE=1` makes the native game print, when it quits, how deep its calls nested and how far its heap grew.
