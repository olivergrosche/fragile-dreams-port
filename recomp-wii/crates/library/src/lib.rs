//! The library with a game's code: made on the player's machine, from their own copy, and opened by the program.
//!
//! A recomp writes the source with `wii_recomp::generate`, compiles it with [`compile::compile`], with the player's Rust
//! compiler or the one [`toolchain::get`] downloads, and at each start opens it with [`open`]. Its [`Stamp`] is the
//! file's name, so a library made from anything else is not taken for it.

pub mod compile;
pub mod toolchain;

use std::path::{Path, PathBuf};
use wii_runtime::shared::{Hook, Open, shared};
use wii_runtime::{Entry, Module};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The one symbol the library exports.
pub const EXPORT: &str = wii_recomp::codegen::EXPORT;

/// Changes with whatever the library is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp(u64);

impl Stamp {
    /// The stamp of what is common to every game (build.rs) and of the text of `own`, the game's: its configuration for the
    /// recompiler and the source files that say what is translated, as `include_str!` gives them.
    pub fn of(own: &[&str]) -> Stamp {
        const COMMON: &str = env!("COMMON");
        // FNV-1a, blind to how git writes the ends of lines; a byte no text has between one file and the next.
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for text in [COMMON].iter().chain(own) {
            for byte in text.bytes().filter(|&b| b != b'\r').chain([0xff]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        Stamp(hash)
    }

    /// The stamp when the library is also made from `bytes`, which are no text: the profile it is compiled with.
    pub fn with(self, bytes: &[u8]) -> Stamp {
        Stamp(bytes.iter().fold(self.0, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)))
    }

    /// The library's file in `folder`, where only libraries of this game are. The same name on every system: none minds
    /// the ending.
    pub fn library(self, folder: &Path) -> PathBuf {
        folder.join(format!("{self}.code"))
    }
}

impl std::fmt::Display for Stamp {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// The tables of an open library.
#[derive(Clone, Copy)]
pub struct Code {
    pub functions: &'static [Entry],
    /// The translated originals of the hooked functions.
    pub originals: &'static [Entry],
    /// Every one has to be set before any of the game's code runs.
    pub hooks: &'static [Hook],
    pub modules: &'static [Module],
}

/// Opens the library in `file`, for as long as the program runs, and puts the program's half and its own together.
///
/// # Safety
/// The file is one that [`compile::compile`] of this same version made: [`Stamp::library`] names no other.
pub unsafe fn open(file: &Path) -> Result<Code> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
    // (Windows looks for a relative path in other folders.)
    let whole = file.canonicalize().map_err(|e| failed(&e))?;
    // SAFETY: the caller's word that its entry is an `Open`; it is never unloaded, and its tables are as long as it says.
    unsafe {
        let library = libloading::Library::new(&whole).map_err(|e| failed(&e))?;
        let open: Open = *library.get(EXPORT.as_bytes()).map_err(|e| failed(&e))?;
        std::mem::forget(library);
        let code = open(shared());
        Ok(Code {
            functions: std::slice::from_raw_parts(code.functions, code.functions_len),
            originals: std::slice::from_raw_parts(code.originals, code.originals_len),
            hooks: std::slice::from_raw_parts(code.hooks, code.hooks_len),
            modules: std::slice::from_raw_parts(code.modules, code.modules_len),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Stamp;

    #[test]
    fn the_stamp_follows_the_text_and_not_how_its_lines_end() {
        assert_eq!(Stamp::of(&["a\nb"]), Stamp::of(&["a\r\nb"]));
        assert_ne!(Stamp::of(&["a", "b"]), Stamp::of(&["ab"]));
        assert_ne!(Stamp::of(&["a"]), Stamp::of(&["b"]));
        assert_ne!(Stamp::of(&["a"]).with(b"b"), Stamp::of(&["a"]).with(b"c"));
    }
}
