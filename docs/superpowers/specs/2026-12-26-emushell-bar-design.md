# EmuShell bar for the browser port – design

The next step of the browser port's design (`2026-12-25-browser-port-design.md`, "Order of work" step 5,
without publishing). Approach chosen by the user on 2026-12-26.

## Intent

The browser version looks and works like the other Emupedia game ports: the Emupedia Shell (EmuShell) game bar
and settings panel around the game. What the shell already gives every game (volume, fullscreen, aspect ratio,
screen effects, export and import of saves) comes with it; the game adds its own volumes, frame rate and keys,
with the names and order the other ports use.

## Goals

- The game bar: sound and volume, aspect ratio, widescreen filler, fullscreen, settings.
- The settings panel: Game (Saved Data), Video (Frame rate, Aspect ratio, Scale, Scaler, Effects,
  Brightness), Sound (master volume, Music, Sound FX, Movies), Controls (Redefine keyboard keys, Redefine
  mouse buttons), User Interface, How to play, About.
- A setting has one value, whether it is changed in the bar or in the game's own screens.
- Saved games and settings can be exported, imported and forgotten.

## Non-goals

- Publishing the site.
- A landing page with art: "Loading…" and "Click to play" stay.
- Gamepad controls (the browser build has no gamepads yet), touch controls, phones.
- The graphics settings of the game's Preferences (anti-aliasing, filtering, widescreen, effects) in the bar:
  they stay in the game.
- Capturing the mouse: the game does not turn with it.

## Anti-goals

- Any change in what the native builds do.
- A change to EmuShell made for this game alone.
- Two stored values for one setting that can disagree.
- A row that does nothing.

## Constraints

- EmuShell is the submodule `wasm/shell` (`https://github.com/Emupedia/emupedia-shell.git`), at its latest
  commit, which the other ports use. The build copies its `web/` folder into the site as `shell/`.
- The game draws its own canvas, so the page uses `createCanvasShell` (without its SDL kit: the game is not an
  SDL game). The shell's id is `fcop`.
- Changes to the project's existing files stay small and behind `cfg(target_arch = "wasm32")`.
- EmuShell is GPL version 2 or later, this project MIT. The repository stays MIT (the shell is a submodule);
  the built site carries both.

## Approaches

1. **The frame only:** bar, panel, and the shell's own rows. Quickest; the game's volumes, frame rate and keys
   stay in its Preferences.
2. **Match the other ports (chosen):** the frame plus the game's volumes, frame rate and key remapping. The
   player finds the same things in the same place as in the other ports; the page needs a way to read and change
   settings of the running game.
3. **Everything:** also the graphics settings. Only duplicates Preferences.

It is built in two stages: the frame first (something to see and use), then the game's settings.

## Design

### The page

- "Loading…" and "Click to play" as now. The click shows the shell's stage, the game's canvas in its frame,
  and starts the game.
- The movie player lies over the game's picture, inside the frame, never over the bar.
- **Scale:** the shell asks for a size; the canvas gets it (times the device pixel ratio) and the game draws
  at it. Smallest size 640x480.
- **Aspect ratio:** the shell shapes the canvas; the game already adapts to the shape of its window.
- **Effects, Scaler, Widescreen filler** copy the game's canvas, so the WebGL context is made to keep its
  drawn picture (`preserveDrawingBuffer`).
- **Brightness** is the shell's filter. The game's gamma slider stays in its Preferences.
- **Sound:** the page's output goes through a gain node that the bar's volume and mute set; the movie player
  follows them too.
- **FPS counter:** the shell's, counting the game's pictures.
- **Fullscreen** is the shell's. The keys it asks the browser to leave to the game: Escape, and W, T, N (Ctrl
  is a default key of the special weapon).
- In the browser the game's Preferences hide what does nothing there or would work against the bar:
  Fullscreen, V-Sync, Resolution (a chosen size would override Scale) and the renderer choice. A stored size or
  software renderer, such as from an imported native `registry.txt`, is ignored there.

### The game's settings from the bar

- The runtime offers the page a snapshot of the current settings (volumes, frame rate, key bindings) and takes
  changes. A change is applied on the game's own thread at its next message pump, the way the game's screens
  apply it, and written to the game's files, which the page keeps already. No game code runs from a page event:
  it could not pause there.
- **Volumes:** Music, Sound FX, Movies, 0 to 100 in the bar, the game's 0 to 127.
- **Frame rate:** the game's own rates, Original (37.5), 60, 75, 100, 120, 144, 165, 240 and 300, and Display
  rate (the default, as now). Unlimited is left out, as a page shows no more pictures than the screen does; a
  stored Unlimited shows as Display rate. The game's stored value is the truth: EmuShell keeps its own copy of
  the choice, which the page keeps equal to it (no change in EmuShell).
- Preferences' "OK" leaves the rate at Display rate when the player did not change it. Today it turns it into a
  fixed number, which then no longer follows the screen.
- The bar follows what the player changes in the game's own screens.

### Keys

- The shell's "Redefine keyboard keys" over the game's binding tables, live, one key for each action (the game
  keeps one): the 14 actions and Transform, for player 1 and, as further groups, player 2. A key does one thing
  (the shell's rule), across both players.
- "Redefine mouse buttons": left, right, middle, back and forward, as the game's own mouse bindings.
- "Reset" gives the game's defaults as at a first start.
- A change is saved to `controls.txt` in the game's format.
- An action bound to a joystick shows as empty.

### How to play and About

- How to play: drawn by the shell from the bindings, plus Escape (pause), Space (skip a movie) and that menus
  work with the mouse.
- About: Future Cop: L.A.P.D. (Electronic Arts, 1998), that this page runs the native Rust port built for the
  browser, and that saves stay in this browser.

### Saved data

- The Game section has a row "Saved Data" with the number of saved games (read from the kept `save.cfg`).
- **Export data:** a ZIP of the kept files (`save.cfg`, `autosave.cfg`, `registry.txt`, `controls.txt`,
  `gamepad.txt`) and the bar's own settings.
- **Import data:** the same file names at any folder depth, so the files of a native game folder import too.
  The page reloads after it, so that the running game cannot write its old state back.
- **Forget data:** the kept files and the bar's settings; downloaded game files stay. The page reloads.

## Testing

- The existing browser checks pass, their helpers finding the canvas inside the shell.
- A new check `wasm/test/shell.mjs`, headless and muted: the bar is there after the start; a volume set in the
  bar is the game's and survives a reload; a key rebound in the bar is in `controls.txt` and moves the robot; a
  frame rate chosen in the bar changes the pictures a second; export, forget and import bring the saves back;
  one screen effect shows a picture that is not black; no errors in the page.
- `cargo test` stays as it is.
- The user tries it in the app's browser pane.

## Left to the builder

The layout of the new JavaScript and Rust, the form of the bridge between page and runtime, finding the game's
functions that apply a volume, the style sheet, help texts and icons.

## Calls made without asking (check these)

- Brightness is the shell's filter, not the game's gamma.
- Fullscreen, V-Sync, Resolution and the renderer choice are hidden in the game's Preferences in the browser.
- The frame rate list is the game's own without Unlimited, plus Display rate.
- The game's "Show FPS" (with its frame time graph) and the bar's FPS counter both stay.
- Player 2's keys are in the list.
- EmuShell itself is not changed.
- No landing page.
