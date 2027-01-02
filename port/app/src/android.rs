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

/// Öffnet die Dateiauswahl (`GameActivity.onUnhandledMessage`). Java legt das Archiv in den Ordner der App und ruft `translation`.
pub fn ask_for_a_translation() {
    unsafe extern "C" {
        fn dlopen(name: *const c_char, how: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // (SDL hat Java geladen; fest gebunden wird es hier nicht.)
    // SAFETY: die schon geladene Bibliothek, und die Funktion nimmt zwei Zahlen; ab 0x8000 gehören sie der App.
    unsafe {
        let sdl = dlopen(c"libSDL3.so".as_ptr(), 2);
        let send = if sdl.is_null() { sdl } else { dlsym(sdl, c"SDL_SendAndroidMessage".as_ptr()) };
        if send.is_null() {
            eprintln!("[mods] SDL_SendAndroidMessage fehlt");
            return;
        }
        let send: extern "C" fn(u32, c_int) -> bool = std::mem::transmute(send);
        send(0x8001, 0);
    }
}

/// `GameActivity.translation(path)`: Das gewählte Archiv liegt dort, und danach braucht es niemand mehr.
///
/// # Safety
/// Nur Java ruft das.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_io_super7_fragiledreams_GameActivity_translation(java: Java, _: *mut c_void, path: *mut c_void) {
    // SAFETY: ein Text aus dem laufenden Aufruf.
    let path = PathBuf::from(unsafe { from_java(java, path) });
    std::thread::spawn(move || {
        crate::mods::add(&path);
        let _ = std::fs::remove_file(&path);
    });
}

/// Der Bewegungssensor des Geräts selbst, fürs Zielen durch Bewegen ohne Controller. Läuft nur, solange der Menüpunkt an ist.
pub fn feel_the_tablet() {
    use std::sync::atomic::Ordering::Relaxed;
    std::thread::spawn(|| {
        let mut sensors = None;
        loop {
            if crate::aim::GYRO.load(Relaxed) == 0 {
                if sensors.take().is_some() {
                    wii_input::device_motion(None);
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
                continue;
            }
            match sensors.get_or_insert_with(Sensors::open) {
                Some(open) => open.read(),
                None => {
                    eprintln!("[steuerung] dieses Gerät hat keinen Bewegungssensor");
                    return;
                }
            }
        }
    });
}

/// `ASensorEvent` der NDK.
#[repr(C)]
#[derive(Clone, Copy)]
struct SensorEvent {
    version: i32,
    sensor: i32,
    kind: i32,
    reserved: i32,
    time: i64,
    values: [f32; 16],
    flags: u32,
    more: [i32; 3],
}

#[link(name = "android")]
unsafe extern "C" {
    fn ASensorManager_getInstanceForPackage(package: *const c_char) -> *mut c_void;
    fn ASensorManager_getDefaultSensor(manager: *mut c_void, kind: c_int) -> *const c_void;
    fn ASensorManager_createEventQueue(manager: *mut c_void, looper: *mut c_void, ident: c_int, callback: *const c_void, data: *mut c_void) -> *mut c_void;
    fn ASensorManager_destroyEventQueue(manager: *mut c_void, queue: *mut c_void) -> c_int;
    fn ASensorEventQueue_enableSensor(queue: *mut c_void, sensor: *const c_void) -> c_int;
    fn ASensorEventQueue_setEventRate(queue: *mut c_void, sensor: *const c_void, micros: i32) -> c_int;
    fn ASensorEventQueue_getEvents(queue: *mut c_void, events: *mut SensorEvent, count: usize) -> isize;
    fn ALooper_prepare(options: c_int) -> *mut c_void;
    fn ALooper_pollOnce(timeout: c_int, file: *mut c_int, events: *mut c_int, data: *mut *mut c_void) -> c_int;
}

struct Sensors {
    manager: *mut c_void,
    queue: *mut c_void,
    weight: [f32; 3],
    /// Welche Achse des Geräts gerade oben ist: 0 oder 1, und ob sie nach oben zeigt.
    up: (usize, f32),
}

const WEIGHT: c_int = 1;
const TURNING: c_int = 4;

impl Sensors {
    fn open() -> Option<Sensors> {
        // SAFETY: Aufrufe der NDK mit ihren eigenen Zeigern; die Schleife gehört diesem Thread, und nur er liest.
        unsafe {
            let manager = ASensorManager_getInstanceForPackage(c"io.super7.fragiledreams".as_ptr());
            if manager.is_null() {
                return None;
            }
            let (weight, turning) = (ASensorManager_getDefaultSensor(manager, WEIGHT), ASensorManager_getDefaultSensor(manager, TURNING));
            if weight.is_null() || turning.is_null() {
                return None;
            }
            let queue = ASensorManager_createEventQueue(manager, ALooper_prepare(1), 1, std::ptr::null(), std::ptr::null_mut());
            if queue.is_null() {
                return None;
            }
            for sensor in [weight, turning] {
                ASensorEventQueue_enableSensor(queue, sensor);
                ASensorEventQueue_setEventRate(queue, sensor, 5000);
            }
            eprintln!("[steuerung] Bewegungssensor des Geräts an");
            Some(Sensors { manager, queue, weight: [0.0, 9.81, 0.0], up: (0, 1.0) })
        }
    }

    fn read(&mut self) {
        // SAFETY: Ein Ereignis ist nur Zahlen, und es werden höchstens so viele geschrieben, wie Platz ist.
        let mut events = [unsafe { std::mem::zeroed::<SensorEvent>() }; 16];
        let got = unsafe {
            ALooper_pollOnce(50, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            ASensorEventQueue_getEvents(self.queue, events.as_mut_ptr(), events.len())
        };
        let (mut turned, mut count) = ([0.0f32; 3], 0.0f32);
        for event in events.iter().take(usize::try_from(got).unwrap_or(0)) {
            match event.kind {
                WEIGHT => self.weight = [event.values[0], event.values[1], event.values[2]],
                TURNING => {
                    turned = [0, 1, 2].map(|i| turned[i] + event.values[i]);
                    count += 1.0;
                }
                _ => {}
            }
        }
        if count == 0.0 {
            return;
        }
        // Oben am Bild ist die Kante, an der das Gewicht zieht. (Liegt es flach, gilt die letzte.)
        let along = usize::from(self.weight[1].abs() > self.weight[0].abs());
        if self.weight[along].abs() > 4.0 {
            self.up = (along, self.weight[along].signum());
        }
        let (gyro, accel) = (upright(turned.map(|v| v / count), self.up), upright(self.weight.map(|v| v / 9.81), self.up));
        wii_input::device_motion(Some(wii_input::motion::Motion { gyro: Some(gyro), accel: Some(accel), touch: None, trackball: false }));
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        // SAFETY: Die Schlange kam von diesem Verwalter.
        unsafe { ASensorManager_destroyEventQueue(self.manager, self.queue) };
    }
}

/// Werte an den Achsen des Geräts, umgerechnet auf das Bild: nach rechts, nach oben, zum Spieler.
fn upright(v: [f32; 3], (along, sign): (usize, f32)) -> [f32; 3] {
    if along == 0 { [-sign * v[1], sign * v[0], v[2]] } else { [sign * v[0], sign * v[1], v[2]] }
}
