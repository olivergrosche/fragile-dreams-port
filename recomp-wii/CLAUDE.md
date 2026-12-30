# Guide for coding agents

Read this before changing recomp-wii with an AI agent. What it is and how it is used: [README.md](README.md).

## Hard rules

- **No emulation.** No CPU or DSP interpreter or JIT, not even as a fallback. The one exception is graphics: the GX command stream
  is read and drawn with Vulkan, and it goes no further.
- **Nothing of a game.** No code, assets, keys, dumps or pictures, nor addresses or settings of any one: the port gives them. What
  comes from FaceShip and only serves *Super Mario Galaxy 2* is behind the feature `galaxy2`; it is not deleted.
- **Licences first.** Before copying code, name the project, its licence and the commit in [docs/research.md](docs/research.md).
- **The translated code depends only on `crates/runtime`.** What changes often goes in another crate: a change there, in `dol`, `ppc`,
  `recomp` or `library/src/compile.rs` makes every player compile their game again.
- **`crates/runtime/src/shared.rs` is C's way only**: the program and the library may come from different compilers.
- **No internet**, but for the Rust compiler as a game is prepared.

## Testing

`cargo check --workspace` (what a port gets: the tests turn features on) and `cargo test --workspace`; the CI also runs the tests with
`galaxy2`, and `crates/library` on Windows with the compiler it downloads (`WII_FETCH=1`).

A change in drawing, sound or timing is tried in a real game before it gets a tag.

## Conventions

Everything in English: code, comments, docs, commits (Conventional Commits) and pull requests. A version is a tag, `vX.Y.Z`; what makes a
port change its code is `feat!:`.
