//! Öffnet die Bibliothek mit dem Spielcode und verbindet sie mit den Ersatzfunktionen. Nach lo12-recomp (GPL-3.0).

use std::path::Path;
use std::sync::OnceLock;
use wii_library::Code;
use wii_runtime::{Cpu, Entry, GuestFn, install_functions, install_modules};

const HOOKS: [&[(&str, GuestFn)]; 6] = [&crate::aim::HOOKS, &crate::hooks::HOOKS, &crate::qol::HOOKS, &crate::remote::HOOKS, &crate::save::HOOKS, &crate::speaker::HOOKS];
static ORIGINALS: OnceLock<&'static [Entry]> = OnceLock::new();

pub fn load(folder: &Path) -> Result<(), String> {
    // Unter dem Stempel ihres Stands. (`FD_CODE`: eine andere, `FD_CODE_FOLDER`: auf Android der private Ordner der App.)
    let folder = std::env::var_os("FD_CODE_FOLDER").map_or_else(|| folder.to_path_buf(), Into::into);
    let file = std::env::var_os("FD_CODE").map_or_else(|| fd_code::library(&folder), Into::into);
    if !file.exists() {
        return Err(format!("{} fehlt: erst fd-code laufen lassen", file.display()));
    }
    // SAFETY: die Bibliothek stammt aus genau diesem Stand, der Name trägt seinen Stempel.
    let Code { functions, originals, hooks, modules } = unsafe { wii_library::open(&file) }.map_err(|e| e.to_string())?;
    for hook in hooks {
        let (_, run) = HOOKS.iter().copied().flatten().find(|(name, _)| *name == hook.name()).ok_or_else(|| format!("keine Funktion für {}", hook.name()))?;
        hook.set(*run);
    }
    let _ = ORIGINALS.set(originals);
    install_functions(functions);
    install_modules(modules);
    Ok(())
}

/// Führt das übersetzte Original einer ersetzten Funktion aus.
pub fn original(address: u32, c: &mut Cpu) {
    match ORIGINALS.get().copied().unwrap_or_default().iter().find(|entry| entry.address == address) {
        Some(entry) => (entry.run)(c),
        None => panic!("{address:#010x} ist nicht ersetzt"),
    }
}
