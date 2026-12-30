//! Threads und Ausgaben. Nach lo12-recomp und FaceShip (GPL-3.0).

use crate::code::original;
use wii_hw::report::{self, GuestArgs};
use wii_hw::sched;
use wii_runtime::{Cpu, GuestFn};

pub const HOOKS: [(&str, GuestFn); 5] = [
    ("clear_picture", hle_clear_picture),
    ("os_save_context", hle_os_save_context),
    ("os_load_context", hle_os_load_context),
    ("os_init_context", hle_os_init_context),
    ("os_report", hle_os_report),
];

extern "C" fn hle_os_save_context(c: &mut Cpu) {
    let context = c.r[3];
    original(0x801a_d730, c);
    sched::context_saved(context);
}

extern "C" fn hle_os_load_context(c: &mut Cpu) {
    sched::load_context(c);
}

extern "C" fn hle_os_init_context(c: &mut Cpu) {
    let context = c.r[3];
    original(0x801a_d930, c);
    sched::context_initialized(context);
}

extern "C" fn hle_os_report(c: &mut Cpu) {
    let text = report::format(c.mem, c.r[3], &mut GuestArgs::new(c, 4));
    eprintln!("[spiel] {}", text.trim_end_matches('\n'));
}

/// Leert Farbe und Tiefe zwischen zwei Durchgängen (3D, Film, Anzeigen). Das Spiel kopiert dafür das halbfertige Bild in den Speicher,
/// aus dem der Schirm liest, bis zu fünfmal je Bild; erst die letzte Kopie sieht man auf der Konsole. Hier geht sie an die
/// Adresse `CLEARS_ONLY`, und die Basis löscht nur.
extern "C" fn hle_clear_picture(c: &mut Cpu) {
    const SET_Z_MODE: u32 = 0x801d_9ae0;
    const COPY_DISP: u32 = 0x801d_7190;
    crate::qol::call(c, SET_Z_MODE, &[1, 3, 1]);
    crate::qol::call(c, COPY_DISP, &[wii_hw::gx::CLEARS_ONLY, 1]);
}
