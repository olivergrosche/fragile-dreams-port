# Fragile Dreams Port

An unofficial native version of *Fragile Dreams: Farewell Ruins of the Moon* (Wii, 2009) for Windows and
Android. It is a static recompilation: the game's PowerPC code is translated to Rust and compiled for
your device, and the graphics commands are drawn with Vulkan. There is no emulator in it.

**There are no game files here.** You need a disc image of your own copy, and the game is
translated on your own device. This project is not connected with Bandai Namco, tri-Crescendo or Nintendo.

## What it adds

- Sharp pictures up to 2160 lines, and full screen
- **No Wii Remote needed.** Keyboard with mouse, gamepad and, on Android, touch: each of them alone can do
  everything, the lamp and the pointer too
- **Other controls, if you want them** (see [below](#free-running-and-shooter-aiming)): Seto runs in any direction, and you aim like in a
  third-person shooter, with the camera over his shoulder
- **Save now**: from the menu, whenever you can move freely. You choose one of the game's five slots, and it asks before it writes over a
  save. You start again at the last entrance of the place you were in
- **More experience** for each beaten enemy (2 to 16 times), if you want
- **Search help**: bars that show how loud the thing you search by ear is, if you want
- **Smoother motion**, if you want: 60 pictures a second instead of the game's 30 (see [below](#smoother-motion))
- Double game speed, if you want
- The file with your saves is copied when it has changed, at each start and before each "Save now". Ten copies are kept
- The game in English, German, French or Japanese, as your system is set or as you choose in the port's menu. The port's own menu is in
  German or English

On Windows a start window comes first, with the settings and the controls; it can be turned off. In the game, the settings are in the menu: `F2`, both sticks held pressed, or the ≡ button on Android.

## Status

This is a first version, and **the game has not been played to its end yet**. Expect a bug here and there.
Tried so far:

- The start up to the subway station, and single later places
- The first boss and the first jellyfish, dying, going on, changing weapons
- Hide-and-seek by ear, all three rounds
- Saving at the campfire and with "Save now", and loading both
- It runs at 30 pictures a second, like the original, or shows 60 with "Smoother motion"

| | Tried on |
| --- | --- |
| Windows 11 | AMD Radeon RX 7600M XT |
| Android 16 | RedMagic Astra 2 (Adreno 840, with the Turnip driver) |

Known limits:

- The bow and the bosses have not been tried with free running and shooter aiming.
- "Save now" has been tried in a few places only. Save at the campfires as well.
- The voices and sounds that came out of the Wii Remote come out of the speakers with everything else. The speaker setting in the
  game's options does nothing.
- The Wii's HOME menu is not there. To get back to the title, quit and start again.
- The picture stays 16:9. Other screens have bars.
- Other phones and tablets have not been tried. Graphics chips other than Adreno use the device's own driver.

## What you need

- 64-bit Windows 10 or 11, a processor with AVX2 (2013 or newer) and a graphics card with Vulkan 1.3
- About 7 GB of free space
- A disc image of the **European** version, game code `R2GP99`, as `.rvz` or `.wia`

The American and Japanese versions do not work: their images are refused. So are translations made from them, such as the Brazilian
Portuguese one of Projeto New Dreams, which is made from the American version. Translations for the European version can work, see
[Translations by fans](#translations-by-fans).

`.iso`, `.wbfs` and `.ciso` images are encrypted. [Dolphin](https://dolphin-emu.org) converts them
to `.rvz` ("Convert File"). Or put your console's common key into the folder `data` as
`common-key.bin`; it is not included here.

## Playing on Windows

1. Download the zip from the [releases](https://github.com/olivergrosche/fragile-dreams-port/releases),
   unpack it into a folder of its own and start `fragiledreams.exe`.
2. Choose your disc image, or drop it on the window.
3. Wait some minutes. The game's files are copied and its code is built for your PC. If you have
   no Rust compiler 1.100 or newer of the `x86_64-pc-windows-gnu` kind, one is downloaded from rust-lang.org (140 MB) and removed
   afterwards.

Later starts show the start window; Enter or A on a gamepad starts the game (there it must be one that Windows takes for an Xbox gamepad). Everything of yours is in the folder `data` next to the
program: the game, your saves (`nand`, copies in `sicherung`), the settings (`optionen.ini`) and
`log.txt`. `data/code` and `data/game` come from your game: do not share them.

| | Keyboard and mouse | Gamepad (Xbox names) |
| --- | --- | --- |
| Walk | W, A, S, D | left stick |
| Lamp and pointer | mouse | right stick, pushed lightly |
| Turn the camera | mouse at the edge of the picture | right stick, pushed fully |
| Attack, talk, choose (A) | left button, Space | A, RB |
| Look through Seto's eyes (B, hold) | right button, Backspace | RT, B |
| Camera behind Seto (Z) | Q, middle button | LT, R3 |
| Crouch (C) | C, left Ctrl | LB, X |
| Bag, map, weapons, about me | Tab, M, F, I, or the arrow keys | D-pad |
| Remote to the ear: your companion speaks | E | Y |
| + | Escape, Enter | Menu |
| − | N | View |
| The port's menu | F2 | both sticks, held for a second; HOME on a real Wii Remote |

### Free running and shooter aiming

Two switches in the port's menu, both off at first. They work with keyboard and mouse, gamepad and touch.

- **Free running**: Seto turns round and runs where you push, instead of walking backwards. His lamp and his blows go where he runs. You can
  also walk while you look through his eyes.
- **Shooter aiming**: the right stick, the mouse or a swipe turns the camera, the lamp and Seto together, up and down too. The camera
  looks over his right shoulder, and the light stays in the middle of the picture.

**Gyro aiming** is a third entry, off at first: turn and tilt the gamepad (on Android also the tablet itself) to aim, only in first person or
always, with its own speed. With "Always" it also moves the pointer in the game's menus. Press the left stick to put the pointer back in
the middle. It needs a gamepad with motion sensors, such as the DualSense; Xbox gamepads have none. On Windows it also needs
`SDL3.dll`, which is in the zip, beside the program. A player has tried it with a DualSense, by cable and Bluetooth, and with a
Steam Controller, for which a speed of 60 to 70 % suits better.

### Smoother motion

The game makes 30 pictures a second. With "Smoother motion" in the port's menu, off at first, the port works out the pictures between them from
how the camera and the figures move, for as many as your screen shows on Windows and for 60 on Android. The game itself goes on at its own
speed. Controls may answer a little later with it. It does nothing at double game speed.

It is new. Tried: walking, turning the camera, menus, a campfire, a jellyfish and the opening film. Not tried: bosses and the later films. On our tablet it
dips below 60 in large places.

### Translations by fans

The port can use translations made for [Riivolution](https://wiibrew.org/wiki/Riivolution) and the **European** version. None is included:
get it from the people who made it, as a `.7z` or `.zip`, and leave it packed.

- **Windows**: in the start window, "Settings", "Add a translation …". Or drop the archive on the window.
- **Android**: in the port's menu in the game, "Add a translation …", then start the game again.

It is then an entry under "Language", after the languages of the disc. Your game files and saves stay as they are. To remove one on Windows,
delete its folder in `data/translations`. A translation that changes the game's code itself is used only in part.

Tried with the Spanish translation 1.1 by [Tío Víctor](https://tiovictor.romhackhispano.org/fragile-dreams-farewell-ruins-of-the-moon/):
title, menus, map, the first subtitles, loading and saving on Windows; title and loading on Android. We have not played it through.

### A real Wii Remote (Windows)

Pair it with Windows by Bluetooth, plug in the Nunchuk, and choose in the port's menu under "Real Wii Remote" whether your sensor bar is below
or above the picture. A player has tried it: pointer, buttons and Nunchuk work. We have none ourselves.

**Touch** (Android): the left half walks, the right half looks around. A tap points there and is A. B stays
pressed when you tap it, until you tap it again. C crouches. The cross at the upper left opens the game's menus, "Ear" makes your companion speak.

**A new version**: close the game and copy the files from the new zip over the old ones. The folder `data`, with your game and your
saves, stays. Sometimes the game's code is then built once more.

## Playing on Android

You need an arm64 device of about 2021 or newer (Cortex-A78, ARMv8.2) with Android 12 or newer and Vulkan 1.3, and about 7 GB of
free space in addition to the image.

1. Copy your disc image to the device, preferably into the `Download` folder.
2. Download the `.apk` from the [releases](https://github.com/olivergrosche/fragile-dreams-port/releases) on the device and install it. Android
   will ask you to allow your browser to install apps.
3. Start the app and choose the image. The app copies the game files and builds the game on your device. To do this it downloads the
   Rust compiler from rust-lang.org (150 MB), which it removes afterwards. On the tablet we tested, this took about two minutes. Please keep the app open until it is done.
   You can then delete the image from the device.

Later starts go straight into the game. After an app update, the game may have to be built again.
Your saves are in `Android/data/io.super7.fragiledreams/files/nand`. **Android deletes them if you uninstall the app.**

## Building

You need [Rust](https://rustup.rs) 1.100 or newer and a C compiler: MinGW-w64 `gcc` on the path for the
`x86_64-pc-windows-gnu` toolchain, which was used here, or the Visual Studio Build Tools for `-msvc`.

```sh
git clone https://github.com/olivergrosche/fragile-dreams-port
cd fragile-dreams-port/port
cargo build --release
```

The program is `port/target/release/fragiledreams.exe`. Copy it into a folder of its own before you start
it: it keeps the game and your saves next to itself, and `cargo clean` would delete them. For Android, see
[port/android/README.md](https://github.com/olivergrosche/fragile-dreams-port/blob/main/port/android/README.md).

## How it is made

| Folder | What is in it |
| --- | --- |
| `port/fd.cfg` | The addresses of the game's functions that the port replaces |
| `port/code` | Translates the game's program and builds the library with it |
| `port/app` | The program: start, controls, camera, speaker, menu, "Save now" |
| `port/android` | The Android app around it |
| `recomp-wii` | The recompiler and what replaces the console, with changes for this game |
| `docs/how-it-works.md` | What was found out about the game |

Most comments in `port` are in German.

## Thanks and licence

This port stands on the work of others:

- [recomp-wii](https://github.com/adriadam10/recomp-wii) and
  [lo12-recomp](https://github.com/adriadam10/lo12-recomp) by adriadam10: the recompiler, the
  runtime and the example this port follows. The folder `recomp-wii` is version 0.2.0 (`a7fa39b`)
  with [our changes](docs/changes-to-recomp-wii.md).
- [FaceShip](https://github.com/tangerineturtle1/Faceship) by tangerineturtle1, which recomp-wii comes from
- [Fragile-Dreams-Launcher](https://github.com/kaiwolft/Fragile-Dreams-Launcher) by kaiwolft, whose notes name the addresses of the
  player and the camera. No code was taken from it
- [wiikit](https://github.com/vs-sr-dev/wiikit), [Dolphin](https://dolphin-emu.org) and
  [libadrenotools](https://github.com/bylaws/libadrenotools)
- The app icon is "moon" from [Lucide](https://lucide.dev), recoloured
  ([ISC and MIT licence](docs/licences/lucide.txt))
- The start window is set in Alegreya Sans by Juan Pablo del Peral ([licence](docs/licences/alegreya-sans.txt)), the title in Cormorant Upright by Christian Thalmann
  ([licence](docs/licences/cormorant.txt)).
  Its picture is drawn by code and shows nothing from the game

The port was largely written by an AI (Claude), directed and play-tested by a human.

Licence: [GPL-3.0-or-later](LICENSE).
