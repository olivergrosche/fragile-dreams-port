//! Android: SDLs Activity lädt das Programm als Bibliothek und ruft `SDL_main` auf einem eigenen Thread. Nach FaceShip (GPL-3.0).

use crate::setup::{self, Image, Step};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::fd::FromRawFd;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use wii_library::compile::{Loader, Toolchain};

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

/// Was Java einer Funktion dieser Bibliothek mitgibt. Aus der Tabelle dahinter braucht es nur drei Einträge.
type Java = *mut *const [*const c_void; 230];

/// # Safety
/// `java` und `text` kommen so aus dem laufenden Aufruf von Java.
unsafe fn from_java(java: Java, text: *mut c_void) -> String {
    // SAFETY: die Plätze 169 und 170 der Tabelle sind GetStringUTFChars und ReleaseStringUTFChars.
    unsafe {
        let get: extern "system" fn(Java, *mut c_void, *mut u8) -> *const c_char = std::mem::transmute((**java)[169]);
        let release: extern "system" fn(Java, *mut c_void, *const c_char) = std::mem::transmute((**java)[170]);
        let chars = get(java, text, std::ptr::null_mut());
        let copy = CStr::from_ptr(chars).to_string_lossy().into_owned();
        release(java, text, chars);
        copy
    }
}

/// # Safety
/// `java` kommt so aus dem laufenden Aufruf von Java.
unsafe fn to_java(java: Java, text: &str) -> *mut c_void {
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    // SAFETY: Platz 167 der Tabelle ist NewStringUTF.
    unsafe {
        let new: extern "system" fn(Java, *const c_char) -> *mut c_void = std::mem::transmute((**java)[167]);
        new(java, text.as_ptr())
    }
}

struct Folders {
    data: PathBuf,
    disc: PathBuf,
    /// Was der Compiler braucht und nicht mitbringt: Androids Bibliotheken zum Binden, libgcc_s und der Lader dazu.
    support: PathBuf,
    loader: PathBuf,
}
static FOLDERS: OnceLock<Folders> = OnceLock::new();
static WORK: Mutex<Option<JoinHandle<Step<()>>>> = Mutex::new(None);

/// Fügt dem geladenen Compiler hinzu, was er auf Android braucht.
pub fn complete(toolchain: &mut Toolchain) -> Step<()> {
    let folders = FOLDERS.get().ok_or("Einrichtung ohne Ordner")?;
    toolchain.android = Some(folders.support.clone());
    toolchain.loader = Some(Loader { program: folders.loader.clone(), libraries: folders.support.join("musl") });
    Ok(())
}

/// `SetupActivity.prepare(home, code, support, loader, language)`: Fehlt noch etwas (1 der Spielcode, 2 das ganze Spiel)?
///
/// # Safety
/// Nur Java ruft das, einmal, bevor etwas anderes läuft.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_io_super7_fragiledreams_SetupActivity_prepare(java: Java, _: *mut c_void, home: *mut c_void, code: *mut c_void, support: *mut c_void, loader: *mut c_void, language: *mut c_void) -> c_int {
    // SAFETY: fünf Texte aus dem Aufruf, und noch läuft kein anderer Thread dieser Bibliothek.
    unsafe {
        let [home, code, support, loader, language] = [home, code, support, loader, language].map(|text| from_java(java, text));
        let argv: Vec<CString> = ["setup", "--android-home", &home].into_iter().filter_map(|a| CString::new(a).ok()).collect();
        let argv: Vec<*const c_char> = argv.iter().map(|a| a.as_ptr()).collect();
        wii_sdl::android::start(argv.len() as c_int, argv.as_ptr(), "einrichtung.log");
        std::env::set_var("FD_LANG", language);
        std::env::set_var("FD_CODE_FOLDER", &code);
        // (Der Compiler legt dort Teile ab, die er danach lädt oder umbenennt.)
        std::env::set_var("TMPDIR", &code);
        let _ = std::fs::create_dir_all(&code);
        let home = PathBuf::from(home);
        let folders = FOLDERS.get_or_init(|| Folders { disc: home.join("game"), data: home, support: support.into(), loader: loader.into() });
        match (setup::has_game(&folders.disc), setup::needed(&folders.disc, &folders.data)) {
            (_, false) => 0,
            (true, true) => 1,
            (false, true) => 2,
        }
    }
}

/// `SetupActivity.begin(fd)`: fängt an, mit dem geöffneten Abbild oder (-1) mit dem Spiel, das schon da ist.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_super7_fragiledreams_SetupActivity_begin(_: Java, _: *mut c_void, image: c_int) {
    let Some(folders) = FOLDERS.get() else { return };
    // SAFETY: Java hat die Datei mit `detachFd` abgegeben.
    let image = (image >= 0).then(|| Image::Open(unsafe { std::fs::File::from_raw_fd(image) }));
    *WORK.lock().unwrap() = setup::begin(image, &folders.disc, &folders.data, false).inspect_err(|e| eprintln!("[setup] {e}")).ok();
}

/// `SetupActivity.progress()`: Tausendstel, dann was geschieht. Beginnt es mit `!`, ging etwas schief, mit `=`, ist alles fertig.
///
/// # Safety
/// Nur Java ruft das.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_io_super7_fragiledreams_SetupActivity_progress(java: Java, _: *mut c_void) -> *mut c_void {
    let mut work = WORK.lock().unwrap();
    let said = if work.as_ref().is_some_and(JoinHandle::is_finished) {
        match work.take().map(JoinHandle::join) {
            Some(Ok(Ok(()))) => "=".into(),
            Some(Ok(Err(e))) => {
                eprintln!("[setup] {e}");
                format!("!{e}")
            }
            _ => format!("!{}", crate::words::t("Die Einrichtung ist abgebrochen, siehe einrichtung.log.", "The setup stopped, see einrichtung.log.")),
        }
    } else {
        let (done, text) = setup::progress();
        format!("{done} {text}")
    };
    // SAFETY: aus dem laufenden Aufruf von Java.
    unsafe { to_java(java, &said) }
}
