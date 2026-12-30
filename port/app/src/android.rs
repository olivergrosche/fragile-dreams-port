//! Android: SDLs Activity lädt das Programm als Bibliothek und ruft `SDL_main` auf einem eigenen Thread. Nach FaceShip (GPL-3.0).

use std::ffi::{c_char, c_int};
use std::sync::OnceLock;

static ARGS: OnceLock<Vec<String>> = OnceLock::new();

pub fn arguments() -> Vec<String> {
    ARGS.get().cloned().unwrap_or_default()
}

/// # Safety
/// `argv` hat `argc` C-Zeichenketten, wie SDL sie übergibt.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn SDL_main(argc: c_int, argv: *const *const c_char) -> c_int {
    // SAFETY: SDLs eigene Argumente, und noch läuft nichts vom Spiel.
    let start = unsafe { wii_sdl::android::start(argc, argv, "spiel.log") };
    let _ = ARGS.set(start.args);
    if let Err(e) = super::play() {
        eprintln!("FEHLER: {e}");
        wii_sdl::android::system_log(&format!("Fragile Dreams: {e}"));
    }
    // Der nächste Start braucht einen frischen Prozess.
    std::process::exit(0)
}

/// Legt den laufenden Thread auf die schnellsten Kerne. Das Spiel rechnet fast alles in einem, und Android ließ ihn auf einem
/// mittleren Kern, während die schnellen schliefen.
pub fn on_the_fastest_cores() {
    unsafe extern "C" {
        fn sched_setaffinity(thread: c_int, size: usize, cores: *const u64) -> c_int;
    }
    let speeds: Vec<(u32, u64)> = (0..64)
        .filter_map(|core| Some((core, std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{core}/cpufreq/cpuinfo_max_freq")).ok()?.trim().parse().ok()?)))
        .collect();
    let fastest = speeds.iter().map(|(_, speed)| *speed).max().unwrap_or(0);
    let cores = speeds.iter().filter(|(_, speed)| *speed == fastest).fold(0u64, |cores, (core, _)| cores | 1 << core);
    // SAFETY: eine Maske von 64 Kernen, die der Aufruf nur liest; 0 ist dieser Thread.
    let done = cores != 0 && unsafe { sched_setaffinity(0, size_of::<u64>(), &cores) } == 0;
    eprintln!("[spiel] schnellste Kerne {cores:#x} ({} MHz): {}", fastest / 1000, if done { "belegt" } else { "nicht möglich" });
}
