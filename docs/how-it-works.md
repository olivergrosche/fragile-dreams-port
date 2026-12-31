# What was found out about the game

Addresses are those of the `main.dol` of the European disc, revision 0 (`R2GP99`). The replaced functions are
in [`port/fd.cfg`](https://github.com/olivergrosche/fragile-dreams-port/blob/main/port/fd.cfg).

## The program

- One `main.dol`, no REL or RSO modules. RVL SDK of February 2009, IOS 53, THP films.
- **Copies that only clear.** `8011c398` clears the picture in the middle of drawing with a copy to the screen, up to
  five times a picture. Shown as pictures of their own they made the films black and the game slow.
- **The sound of the films.** The film player (`8004fc94`) hands over a buffer and then replaces it with the mixed one.
  A late buffer must not start before that.
- The language of the console chooses the texts: 1 English, 2 German.

## Camera and pointer (`port/app/src/aim.rs`)

- Player `80309bc0`, camera `80308420`. `8000b20c` moves it behind the player, `8000a940` is the look through his eyes, `8000c000` puts it in its place.
- The camera's object has tilt and turn at +0x10 and +0x14. The game turns it by itself when the pointer is far from the middle.
- `8001b498` (at `8001b4fc`) compares the remote's tilt with that of a telephone at the ear. That is the only gesture in the main loop.

## Sounds to search for (`port/app/src/qol.rs`)

Eight places from `80301830`. `800c6678` gives the loudness by distance and direction. The byte `80410fe8` says whether they come from the
remote; the port keeps it at 0.

## Experience (`port/app/src/qol.rs`)

`800daf68(player, points)` is where all of it arrives. Level and points are at `80315558` and `8031555c`. The table at `802b9d30` has 35 levels:
number, points needed, life, attack.

## Saving (`port/app/src/save.rs`)

- `Fragile.sav` has five slots of 0x3000 bytes from 0x1000. A slot has a head at +0x80, the game's data (`80317940`, 0x1740 bytes) at +0xc0 and the
  things carried and stored after it.
- The game's own steps are `800599ec` (read the file), `800599f8(slot)` (write), `80059a24` (0x1f: ready) and `80059a18` (finish).
- **After loading, the game starts at the stage** (data +0x730), that is, at the last campfire; the table is at `802ad5d0`. The place in the file is
  cleared. "Save now" puts a mark, the entrance and the stage into those fields, and after loading the port hands the place and the entrance to
  `80018d9c(manager, place, entrance)`. Saves without the mark are left to the game.
- The game writes to `/tmp` first and then moves the file. If it is ended in between, the rest makes every later save fail; the port clears
  the folder at the start.

## Free running and shooter aiming

- `800dc7e8(player, angle)` says whether Seto turns round or walks backwards. `800dc900(player)` holds the lamp towards the pointer and turns his
  body when the upper body cannot turn further; the point is at player +0xb934, the light on the walls follows `803170cc`.
- `80019ec0` says whether one looks through his eyes. The walking states ask it and stop.
- The camera behind him (`8000b20c`, placed by `8000c000`) circles around his position. While it is worked out, the port lets him stand beside
  himself. The game aims it at a point above him itself (`800eb654`), so tilting means raising or lowering it.
- When the camera would move less than a centimetre in a picture, the game puts it back (`8000b9a4`): slow turns never arrived.

## Testing without hands

`--hidden --mute` keeps the window off the screen and silent. `--seconds N` ends the program by
itself and writes a picture every second to `data/shots`. `--press "20:A,31:0.5/0.7"` presses buttons
at those seconds (`port/app/src/script.rs`), and with `FD_STEUER=FILE` the program reads steps from a
file while it runs (`port/app/src/steer.rs`).
