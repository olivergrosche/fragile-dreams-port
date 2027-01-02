# Changes to recomp-wii

The folder `recomp-wii` is [adriadam10/recomp-wii](https://github.com/adriadam10/recomp-wii) 0.2.0
(commit `a7fa39b`), changed in December 2026 and January 2027:

- `hw`: a FIFO of the graphics chip's own, apart from the processor's; HID2 for every thread; a late
  sound buffer is waited for instead of being played as silence, and settles for a moment before it plays, as the
  film player swaps it
- `gx`: copies to the screen that only clear the picture clear it and are not shown; a copy of the picture leaves a mark in memory, so
  that data the game loads again over it is not overwritten by the old copy
- `library`: compiles the game's library for arm64 Android too, with the NDK's libraries; and on Android itself, with
  the Rust compiler that is made for musl, started by musl's loader
- `render`: on Android each picture gets the moment it is to be shown (`VK_GOOGLE_display_timing`); a port's menu can show bars
  over the game; a test window beside the screen
- `input`, `render`: touch controls for a game without Galaxy's pictures (the left half of the screen walks, the right one looks),
  with buttons that stay pressed, a cross for the game's menus and a menu button; simulated pads, keys and fingers for tests
- `input`: tells whether the first player's real Wii Remote is what is played on now
- `hw`: the graphics commands run on a thread of their own, as the console's graphics processor runs beside its processor, and what the
  game writes to the command pipe is gathered (`WII_GX_THREAD=0`: as before). The game's thread waits for it where the console's would.
  The pixel engine's two interrupt flags read as 0, as on the console: a handler that wrote back what it read lost the other interrupt
- `render`: pictures between the game's frames for a game of 30 frames a second: they are given up only when the game has to wait for the
  drawing, each is an even step after the last, none go between the frames of a film that is as fast as the screen, and flat things are
  not taken for others far off on the screen, the pieces of a button stay together, and a frame that
  copies what the one before left is drawn only once. Figures the game bends itself go point by point,
  the camera is told from a character turning round, and a flame just lit goes as the one next to it
- `input`: how far a gamepad or the device itself was turned, for a game's own camera; a real Wii Remote's HOME button opens the menu at once
- `hw`: says what a Riivolution package would change before it is turned on
- Left out: nothing but `.git` and `target`; `CLAUDE.md`, a link to `AGENTS.md` there, is a copy here

To see them all: `git diff --no-index` between a clone of the original at that commit and this folder.
