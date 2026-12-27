# Dialogs in the main menu's style: design

## Intent

The pause menu and Preferences look like Windows dialogs in the game's colours. They are to look
like the main menu: its textured metal plate with the silver handles, rounded blue buttons that
turn gold when pointed at, dark inset fields, and lettering like the menu's. Approved from a
mock-up (2026-12-27).

## Art

The pieces are cut at run time from the player's own `febmp.bin` (the menu art: a count, then BMP
files one after another, 16 bits a pixel). Nothing of it goes into the project or the built site.

| Piece | Picture (index, size) |
|---|---|
| plate texture, handles | 64, 640x324 |
| button, button pointed at | 81 and 82 (NEW GAME), 180x30: ends and a column without letters |
| drop-down arrow, pointed at | 124 and 125, 21x11 |

A picture of another size there, or no `febmp.bin`: the plain style as before.

## Lettering

Orbitron (open licence, already in `launcher/assets`), drawn with `ab_glyph`. The menu's own
letters are parts of pictures and cannot spell new words. Capitals, as the menu; typed names keep
their case. Text too wide for its place is drawn closer, then smaller.

## Scope

All the game's dialogs, as they share the drawing code (pause menu, Preferences, Audio, Keyboard,
Gamepad, Advanced Graphics, Load and Save, messages), on the desktop and in the browser. Where
controls are and what they do does not change. The handles are drawn outside a dialog where there
is room for them.

## Checking

`wasm/test/pause.mjs`: the handles beside the pause menu, and a button turning gold under the
mouse. Unit tests for reading the pictures. The other browser checks must still pass, and the
screens are looked at.
