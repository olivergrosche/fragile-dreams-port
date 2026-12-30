//! Deutsch, wenn das System deutsch ist, sonst Englisch. `FD_LANG=de|en` legt es fest (auf Android gibt es die App vor).

use std::sync::OnceLock;

pub fn german() -> bool {
    static GERMAN: OnceLock<bool> = OnceLock::new();
    *GERMAN.get_or_init(|| match std::env::var("FD_LANG") {
        Ok(set) => set.starts_with("de"),
        Err(_) => system_is_german(),
    })
}

pub fn t<'a>(german_text: &'a str, english: &'a str) -> &'a str {
    if german() { german_text } else { english }
}

#[cfg(windows)]
fn system_is_german() -> bool {
    // SAFETY: nimmt nichts entgegen.
    let language = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    language & 0x3ff == 0x07
}

#[cfg(not(windows))]
fn system_is_german() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty())).is_some_and(|v| v.starts_with("de"))
}
