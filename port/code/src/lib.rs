//! Übersetzt main.dol aus dem Abbild des Spielers in Rust-Quelltext; `wii_library` baut daraus die Bibliothek.
//! Aufbau nach lo12-recomp (GPL-3.0, adriadam10).

use std::path::{Path, PathBuf};
pub use wii_library::Result;
use wii_library::Stamp;
use wii_recomp::{Analysis, Config, GenStats, RegionMap};

const CONFIG: &str = include_str!("../../fd.cfg");
/// In so viele Teile wird der Code zum gleichzeitigen Übersetzen zerlegt.
const PARTS: usize = 128;

pub fn translate(game: &Path, out: &Path) -> Result<GenStats> {
    let dol = wii_dol::Dol::parse(std::fs::read(game.join("sys/main.dol"))?)?;
    let config = Config::parse(CONFIG)?;
    let region = RegionMap::parse("game R2GP99\nrange 7e000000 81800000 0")?;
    let entries: Vec<u32> = config.entries.iter().copied().collect();
    let analysis = Analysis::run_with(&dol, &entries);
    for addr in config.hooks.keys().chain(&config.noreturn) {
        if !analysis.entries.contains_key(addr) {
            return Err(format!("fd.cfg: {addr:#010x} ist kein Funktionsanfang").into());
        }
    }
    std::fs::create_dir_all(out)?;
    let options = wii_recomp::Options { parts: PARTS, config, region, modules: Vec::new() };
    Ok(wii_recomp::generate(&analysis, out, &options)?)
}

pub fn stamp() -> Stamp {
    Stamp::of(&[CONFIG, include_str!("lib.rs")])
}

pub fn library(folder: &Path) -> PathBuf {
    stamp().library(folder)
}
