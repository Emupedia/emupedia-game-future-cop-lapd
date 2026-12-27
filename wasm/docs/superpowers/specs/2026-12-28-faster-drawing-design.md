# Faster drawing in the browser (WebGL 2 missions)

## Intent

Lower the processor load of a WebGL 2 mission, so that weaker devices have headroom and a laptop
spends less battery. Chosen over a "Use VBO" option (2026-12-28): the game works out every
vertex on the processor, and only a small part of the load is that work.

Not a goal: more frames on a fast computer (a mission already runs at its 60 limit), a change
in how the game looks, a new setting.

## Measured (headless Chrome, standing and walking in the first mission, 1280x960)

The page is busy 30-35% of the time. Of that busy time (parts overlap):

| Where | Share |
|---|---|
| The game's wait for the next frame (`fps::clock`), drawing left out | about 25% |
| Reading the clock (`now`, `Instant::elapsed`) | about 11% |
| Browser internals (`(program)`) | 15% |
| Display list to triangles (`glide::add`) | 12% |
| Drawing the batches (`glide::flush`) | 12% |
| Depth bookkeeping for the depth buffer (`ao::depths`, `ao::point`) | 7% |
| Calls from the program into the page (`wasm-to-js`) | 7% |

The wait: between pictures the program sleeps until 2 ms before the next one and spins for the
rest, because a browser timer can be late. At 60 pictures a second that is 120 ms of spinning
each second. Every turn of the spin reads the browser's clock three times: the game's own clock
call, the check after every platform call whether the page is owed a turn
(`window::breathe`), and the pacer's own look.

## Approaches

1. **Stop the spinning** (chosen first). In the browser, wait for the next picture by the page's
   own animation frame (`requestAnimationFrame`), which is when a picture is shown anyway, with a
   timer behind it for a page out of sight. No spin, no clock reads in between. Touches
   `fps::clock`, the browser scheduler (`host/web/thread.rs`, `wasm/web/sched.js`). Expected: a
   quarter or more of the busy time. Risk: uneven pacing, which the game has had before.
2. **Read the clock less** (with 1). `window::breathe` looks at the clock after every platform
   call; let it look once in some dozens of calls. Small and safe. Expected: a few percent.
3. **Cheaper drawing** (after 1 and 2, if measurements still say so). `glide::flush` sets every
   uniform and binding for every batch: keep what is set and change what differs. `glide::add` and
   the depth bookkeeping: less work a vertex. Expected: 5-10%. More code, more places for a
   picture to differ.

## How it is checked

- A browser check counts the game's clock reads a second in a mission: thousands now, hundreds
  at most afterwards (a counter for the checks only, as `fcop.frames`).
- Frames: still 60 a second, and the times between pictures no more uneven than before (taken
  from the page's frame callbacks before and after, same place, same settings), at 60 and at the
  original 37.5.
- A hidden page and a page brought back: the mission goes on (`context-lost.mjs` and `shell.mjs`
  cover hiding).
- The busy share, profiled before and after. Not a check: it depends on the computer.
- For approach 3: the pictures must be the same pixel for pixel.

## Left to the builder

The interface of the frame wait in the browser scheduler; how often `breathe` looks at the
clock, so long as sound keeps playing while a mission loads.
