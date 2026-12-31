# Changes to recomp-wii

The folder `recomp-wii` is [adriadam10/recomp-wii](https://github.com/adriadam10/recomp-wii) 0.2.0
(commit `a7fa39b`), changed in December 2026:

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
- Left out: nothing but `.git` and `target`; `CLAUDE.md`, a link to `AGENTS.md` there, is a copy here

To see them all: `git diff --no-index` between a clone of the original at that commit and this folder.
