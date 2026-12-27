# Interaction highlight: design

## Intent

Nothing in the game shows what reacts to the Action button. When the player's robot faces
something that a press of Action would work on right now, it is tinted green. A setting in
Preferences turns it off; it is on by default.

## What reacts to a press

Read from the game's code and the mission files. The game asks for a fresh press (robot data
+0x40 == 0, kept by 0x4465c0) in these places only, and none of them checks which way the robot
faces:

| Thing | Where the game asks | Notes |
|---|---|---|
| claimable turret (kind 36) | 0x41c920, at the touch (handler 0x41bc60, message 10) | Precinct Assault |
| lift or platform (kind 10) | 0x430500 | stood on; some move by themselves |
| script box (list [0x4a05ac], flag 4) | 0x420150 | invisible; consoles stand at most of them |
| touch trigger (kinds 14, 38, flag 4) | 0x41f4c0, message 10 | invisible |
| moving mechanism (kind 32, state 2) | 0x41ebb0 | |

## Behaviour

- **In range:** the game's own test, so exactly as far as the game allows, and only while a press
  would do something (a turret not yet claimed and open to the player's team, a lift at rest).
- **Facing:** within 60 degrees either side of the robot's heading. Standing on a lift, or right
  over the thing, counts whichever way it faces.
- **What lights up:** the thing itself. For a box or trigger, the lift, prop or beacon with a model
  at it; where there is none, the floor tiles under it. (In the missions visited, every
  spot had one.)
- **Look:** a steady, see-through green: the thing's own picture shows through it (first a slowly
  pulsing white; changed after playing it).
- **Setting:** "Highlight Interactables" in Preferences (REG_DWORD `HighlightInteractables`,
  default on; `FCOP_HIGHLIGHT=0/1`), on the desktop and in the browser. Only the 3D renderer
  draws it.
- The game's logic is watched, never changed. In a network game only this computer's player counts.

## Approaches

1. **Brighten the object** (chosen): uses the drawing the game already does; small change.
2. Outline around the object: crisper, but an extra drawing pass and more work.
3. Ring or arrow at the spot: simplest, but marks the place instead of the object.

## Testing

Unit tests for the rules (facing, the touch tests, what a press would do). In the browser: the
robot moved to one of each kind, the thing lit with the setting on and not with it off.
