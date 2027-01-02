//! Die Sprache des Spiels und der eigenen Texte. Gewählt wird sie im Menü, sonst gilt die des Systems. `FD_LANG=de|en|fr|ja` ersetzt
//! die des Systems (auf Android gibt es die App vor). Eigene Texte gibt es nur auf Deutsch und Englisch.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const ENGLISH: u32 = 1;
pub const GERMAN: u32 = 2;
pub const FRENCH: u32 = 3;
pub const JAPANESE: u32 = 4;

/// Eine Übersetzung von Fans: Das Spiel nimmt seine englischen Texte, die sie ersetzt, und die eigenen sind in der Sprache des Systems.
pub const TRANSLATION: u32 = 5;

/// Was beim Start gewählt war; 0 heißt: wie das System.
static CHOSEN: AtomicU32 = AtomicU32::new(0);

/// Gilt für die eigenen Texte bis zum Ende: Mitten im Spiel wechselt auch dessen Sprache nicht.
pub fn choose(language: u32) {
    CHOSEN.store(language, Relaxed);
}

fn german() -> bool {
    match CHOSEN.load(Relaxed) {
        GERMAN => true,
        ENGLISH => false,
        _ => system() == GERMAN,
    }
}

pub fn t<'a>(german_text: &'a str, english: &'a str) -> &'a str {
    if german() { german_text } else { english }
}

/// Die Nummer der Konsole für die Sprache des Spiels.
pub fn console(chosen: u32) -> u8 {
    match if chosen == 0 { system() } else { chosen } {
        JAPANESE => 0,
        GERMAN => 2,
        FRENCH => 3,
        _ => 1,
    }
}

/// Welche Texte das Spiel nehmen soll (in seiner Zählung), wenn beim Start eine Sprache gewählt war. Sonst gilt die im Spielstand.
pub fn wanted() -> Option<u32> {
    match CHOSEN.load(Relaxed) {
        JAPANESE => Some(0),
        ENGLISH | TRANSLATION => Some(1),
        FRENCH => Some(3),
        GERMAN => Some(5),
        _ => None,
    }
}

fn named(name: &str) -> u32 {
    match name.get(..2) {
        Some("de") => GERMAN,
        Some("fr") => FRENCH,
        Some("ja") => JAPANESE,
        _ => ENGLISH,
    }
}

fn system() -> u32 {
    static SYSTEM: OnceLock<u32> = OnceLock::new();
    *SYSTEM.get_or_init(|| std::env::var("FD_LANG").map_or_else(|_| of_the_system(), |set| named(&set)))
}

#[cfg(windows)]
fn of_the_system() -> u32 {
    // SAFETY: nimmt nichts entgegen.
    let language = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    match language & 0x3ff {
        0x07 => GERMAN,
        0x0c => FRENCH,
        0x11 => JAPANESE,
        _ => ENGLISH,
    }
}

#[cfg(not(windows))]
fn of_the_system() -> u32 {
    named(&["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty())).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_gets_its_own_number_for_each_language() {
        assert_eq!([ENGLISH, GERMAN, FRENCH, JAPANESE, TRANSLATION].map(console), [1, 2, 3, 0, 1]);
        assert_eq!(["de_DE.UTF-8", "fr", "ja", "pt_BR", "", "é"].map(named), [GERMAN, FRENCH, JAPANESE, ENGLISH, ENGLISH, ENGLISH]);
    }
}
