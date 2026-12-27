# Interaction highlight: implementation plan

**Spec:** `wasm/docs/superpowers/specs/2026-12-27-interaction-highlight-design.md`
**Execution:** in this session, test first.

## Tasks

1. **Rules** (`src/platform/highlight.rs`): pure functions for facing, the claim's distance, the box
   overlap and the lift's "would a press move it". Unit tests first.
2. **Watching** (hooks on 0x41bc60, 0x41f4c0, 0x41ebb0, 0x430500, 0x420150): each game frame, the
   things a press would work on for a local player. Test hooks in the browser build list them and
   move the robot.
3. **Drawing:** the records `model_draw` makes for a highlighted thing are noted; the walker tells
   the renderer; the shader brightens them.
4. **Setting:** the box in Preferences.
5. **Floor tiles** under a box or trigger with nothing to light.
6. **Check** (`wasm/test/highlight.mjs`): a turret, a lift, a console, a beacon and a floor spot
   lit with the setting on, unlit with it off; then all the other checks. Done 2026-12-27.

## Review focus

- A turret already claimed, or the other team's, stays dark.
- A lift in motion stays dark.
- Turning the setting off takes the light away at once.
- The game's own behaviour is unchanged (the hooks only read).
- Nothing left lit after leaving a mission or loading another.
