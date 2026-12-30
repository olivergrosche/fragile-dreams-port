# recomp-wii

> A copy of [adriadam10/recomp-wii](https://github.com/adriadam10/recomp-wii) 0.2.0 (`a7fa39b`), modified in December 2026
> for the Fragile Dreams port.

What the native ports of Wii games (static recompilations) have in common, in Rust: the recompiler, which translates a game's PowerPC
code to Rust ahead of time, and what replaces the console around it. A port adds what belongs to its game: the addresses of its
functions, what it does in place of some of them, and its menu.

It comes from [FaceShip](https://github.com/tangerineturtle1/Faceship), tangerineturtle1's recompilation of *Super Mario Galaxy 2*, with
what [lo12-recomp](https://github.com/adriadam10/lo12-recomp) added to play a game built on other libraries. What is taken from where:
[docs/research.md](docs/research.md).

There is no processor emulation, neither an interpreter nor a JIT, and nothing of any game is here.

## What there is

| Crate | What it does |
|---|---|
| `disc`, `dol` | Reads a disc image (ISO, WBFS, CISO, WIA, RVZ) and the executable in it |
| `ppc`, `recomp` | Decodes and analyses the code, RSO modules too, and writes it as Rust |
| `library` | Compiles that on the player's machine into a library, with a Rust compiler it downloads if there is none, and opens it |
| `runtime` | The processor's registers and the memory, for the translated code |
| `hw` | The system: IOS, files, saves, interrupts, threads, Riivolution mods, crash reports |
| `gx`, `render`, `hd` | Reads the graphics commands and draws them with Vulkan; texture packs |
| `audio` | The AX and JAudio sound programs, and the output |
| `input`, `settings`, `xr`, `sdl` | Keyboard, mouse, gamepads and real Wii Remotes; the player's settings; VR; SDL 3 |
| `look`, `formats`, `assets`, `j3d` | FaceShip's menu, and readers for the files it is drawn with |
| `game` | What the port says of its game: title, versions, window class |
| `perf`, `presence` | Measurements for the overlay; Discord |

Linux and Windows are what is tested. FaceShip's code for macOS and Android is kept, and not compiled here.

## Using it

Take the crates by tag, all with the same one:

```toml
wii-hw = { git = "https://github.com/adriadam10/recomp-wii", tag = "v0.2.0" }
```

1. First thing in `main`, say what the game is: `wii_game::set(Game { … })`.
2. Write the recompiler's configuration (the directives are in `crates/recomp/src/config.rs`), and translate with
   `wii_recomp::generate`.
3. Compile the result with `wii_library::compile::compile`, under a `Stamp` of the configuration and of the source that decides what is
   translated. At each start, `wii_library::open`.
4. Copy [.cargo/config.toml](.cargo/config.toml): the program and the library are compiled for the same processor.
5. If the port wants its game faster, a profile: which functions run, from a few games played with a library made with `Profile::Count`
   and put together by `llvm-profdata merge --sparse`. In the program as an `.xz`, given to the compiler by `Profile::unpack` and to the
   stamp by `Stamp::with`. In lo12-recomp the game's code takes from 4 to 18 % fewer cycles with it, by event; its `tools/train.sh` is the example.
6. The menu while playing is the port's own, by `wii_render::pause::set_pause_menu`; without one, it is FaceShip's.

lo12-recomp is a whole example. What only *Super Mario Galaxy 2* has is behind the feature `galaxy2` of `input`, `look`, `presence` and
`render`, which is off.

**A version that changes `dol`, `ppc`, `recomp`, `runtime` or `library/src/compile.rs` makes every player compile their game again**, some
ten minutes: the port's changelog should say so.

## Building

`cargo test --workspace`, with SDL 3 installed on Linux.

## Licence

[GPL-3.0-or-later](LICENSE), and so is any port made with it.
