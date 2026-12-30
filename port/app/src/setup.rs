//! Der erste Start am PC: holt die Dateien des Spiels aus dem Abbild des Spielers und baut die Bibliothek mit dem Spielcode.
//! Nach `prepare.rs` von lo12-recomp (GPL-3.0). Den Schlüssel der Konsole bringen wir nicht mit: Ein .rvz oder .wia braucht keinen,
//! für die anderen Formate legt ihn der Spieler als `common-key.bin` in den Datenordner.

use crate::words::t;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use wii_disc::{DiscHeader, Error, extract_opened, load_key_file, open_image};
use wii_library::{compile, compile::Toolchain, toolchain};

type Step<T> = Result<T, String>;

const ID: &str = "R2GP99";
/// Das main.dol, mit dem der Port geprüft ist: das europäische (FNV-1a).
const TRIED: u64 = 0xc655_4d20_3e9e_a302;

/// Wie weit es ist, in Tausendsteln, und was gerade geschieht.
static DONE: AtomicU32 = AtomicU32::new(0);
static TEXT: Mutex<&'static str> = Mutex::new("");

fn at(from: f32, to: f32, done: f32, text: &'static str) {
    let whole = ((from + (to - from) * done.clamp(0.0, 1.0)) * 1000.0) as u32;
    let mut now = TEXT.lock().unwrap();
    if *now != text || whole / 100 != DONE.load(Relaxed) / 100 {
        eprintln!("[setup] {:3} % {text}", whole / 10);
    }
    *now = text;
    DONE.store(whole, Relaxed);
}

/// Was noch fehlt, bevor das Spiel starten kann.
pub fn needed(disc: &Path, data: &Path) -> bool {
    !has_game(disc) || !fd_code::library(&data.join("code")).exists()
}

/// (Das main.dol kommt beim Entpacken zuletzt: ohne es ist der Ordner nicht fertig.)
fn has_game(disc: &Path) -> bool {
    disc.join("sys/main.dol").exists()
}

/// Richtet ein. `Ok(false)`: Der Spieler hat abgebrochen.
pub fn run(image: Option<PathBuf>, disc: &Path, data: &Path, hidden: bool) -> Step<bool> {
    window::alone();
    let image = match image {
        // (Ein genanntes Abbild gilt auch, wenn schon ein Spiel da ist: So wechselt man es.)
        Some(image) => Some(image),
        None if has_game(disc) => None,
        None => match window::choose_image() {
            Some(image) => Some(image),
            None => return Ok(false),
        },
    };
    let (disc, data) = (disc.to_path_buf(), data.to_path_buf());
    window::show_while(hidden, move || prepare(image.as_deref(), &disc, &data, hidden))
}

fn prepare(image: Option<&Path>, disc: &Path, data: &Path, hidden: bool) -> Step<()> {
    let code = data.join("code");
    // (Gemessen: entpackt 3,8 GB, beim Bauen kommen Compiler und Teile dazu.)
    let gigabytes = if image.is_some() { 7 } else { 2 };
    if window::free_space(data).is_some_and(|free| free < gigabytes << 30) {
        return Err(format!("{} {gigabytes} GB.\n{}", t("Zu wenig Platz auf dem Laufwerk. Gebraucht werden etwa", "Not enough space on the drive. Needed are about"), data.display()));
    }
    if let Some(image) = image {
        extract(image, disc, &code, &data.join("common-key.bin"))?;
    }
    let dol = std::fs::read(disc.join("sys/main.dol")).map_err(|e| e.to_string())?;
    let sum = dol.iter().fold(0xcbf2_9ce4_8422_2325_u64, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    if sum != TRIED {
        eprintln!("[setup] this main.dol ({sum:#018x}) is not the one the port was tried with");
        let ask = t(
            "Das ist eine andere Fassung von Fragile Dreams als die, mit der dieser Port gemacht ist (Europa, Rev. 0). Sie läuft wahrscheinlich nicht richtig.\n\nTrotzdem versuchen?",
            "This is another version of Fragile Dreams than the one this port was made with (Europe, rev. 0). It will probably not work properly.\n\nTry it anyway?",
        );
        // Ohne main.dol fragt der nächste Start wieder nach einem Abbild.
        let again = |why: String| {
            let _ = std::fs::remove_file(disc.join("sys/main.dol"));
            why
        };
        if image.is_some() && !hidden && !window::agrees(ask) {
            return Err(again(t("Abgebrochen. Beim nächsten Start kannst du ein anderes Abbild wählen.", "Cancelled. At the next start you can choose another image.").into()));
        }
        return make_code(disc, &code).map_err(|e| again(format!("{}\n{e}", t("Diese Fassung des Spiels geht nicht.", "This version of the game does not work."))));
    }
    make_code(disc, &code).map_err(|e| e.to_string())
}

fn extract(image: &Path, disc: &Path, code: &Path, key: &Path) -> Step<()> {
    let text = t("Kopiert die Dateien des Spiels", "Copying the game's files");
    at(0.0, 0.1, 0.0, text);
    let unreadable = |e: Error| format!("{}\n{e}", t("Das ist kein lesbares Wii-Abbild.", "This is not a Wii disc image that can be read."));
    let mut image = open_image(image).map_err(unreadable)?;
    let header = DiscHeader::read(image.as_mut()).map_err(unreadable)?;
    if header.game_id != ID {
        return Err(format!("{} {} ({}).", t("Gebraucht wird Fragile Dreams (R2GP99). Das hier ist", "Fragile Dreams (R2GP99) is needed. This is"), header.title, header.game_id));
    }
    let key = (!image.keeps_decrypted() && key.exists()).then(|| load_key_file(key)).transpose().map_err(|e| e.to_string())?;
    // Der übersetzte Code gehört zum alten Spiel.
    if code.exists() {
        std::fs::remove_dir_all(code).map_err(|e| format!("{}: {e}", code.display()))?;
    }
    match extract_opened(image.as_mut(), key.as_ref(), disc, |done, total, _| {
        at(0.0, 0.1, done as f32 / total.max(1) as f32, text);
        Ok(())
    }) {
        Ok(_) => Ok(()),
        Err(Error::Key(_)) if key.is_some() => Err(t("common-key.bin passt nicht zu dieser Disc.", "common-key.bin does not fit this disc.").into()),
        Err(Error::Key(_)) => Err(t(
            "Dieses Abbild ist verschlüsselt. Nimm ein .rvz (Dolphin wandelt es um) oder lege den Schlüssel deiner Konsole als common-key.bin in den Datenordner.",
            "This image is encrypted. Use an .rvz (Dolphin can convert it), or put your console's key into the data folder as common-key.bin.",
        )
        .into()),
        Err(e) => Err(e.to_string()),
    }
}

fn make_code(disc: &Path, folder: &Path) -> fd_code::Result<()> {
    let library = fd_code::library(folder);
    if !library.exists() {
        let source = folder.join("source");
        at(0.1, 0.15, 0.0, t("Übersetzt das Spiel", "Translating the game's code"));
        fd_code::translate(disc, &source)?;
        // Der Compiler des Spielers, wenn er einen hat, sonst einer nur hierfür.
        let own = Toolchain::installed().is_some_and(|own| {
            eprintln!("[setup] {}, in {}", own.version, own.sysroot.display());
            compile_with(&own, &source, folder).inspect_err(|e| eprintln!("[setup] it could not: {e}")).is_ok()
        });
        if !own {
            let text = t("Lädt den Rust-Compiler (140 MB)", "Downloading the Rust compiler (140 MB)");
            let fetched = toolchain::get(folder, &|done| at(0.15, 0.25, done, text)).map_err(|e| {
                format!("{}\n{e}", t("Der Rust-Compiler ließ sich nicht laden. Prüfe die Internetverbindung und starte noch einmal.", "The Rust compiler could not be downloaded. Check the internet connection and start again."))
            })?;
            compile_with(&fetched, &source, folder)?;
        }
    }
    clean(folder);
    at(0.0, 1.0, 1.0, t("Fertig", "Ready"));
    Ok(())
}

/// Räumt weg, was beim Bauen übrig blieb: Quelltext, Teile, Compiler und der Spielcode früherer Fassungen des Programms.
fn clean(folder: &Path) {
    let library = fd_code::library(folder);
    for old in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| *path != library) {
        let _ = if old.is_dir() { std::fs::remove_dir_all(old) } else { std::fs::remove_file(old) };
    }
}

fn compile_with(toolchain: &Toolchain, source: &Path, folder: &Path) -> fd_code::Result<()> {
    let text = t("Baut das Spiel für diesen PC, das dauert ein paar Minuten", "Building the game for this PC, this takes a few minutes");
    at(0.25, 1.0, 0.0, text);
    compile::compile(toolchain, fd_code::stamp(), source, folder, compile::jobs(), &|done| at(0.25, 1.0, done, text)).map(drop)
}

/// Ohne Windows nur im Terminal: `--image DATEI`.
#[cfg(not(windows))]
mod window {
    use super::Step;
    use std::path::PathBuf;

    pub fn choose_image() -> Option<PathBuf> {
        eprintln!("[setup] --image FILE is needed the first time");
        None
    }

    pub fn alone() {}

    pub fn free_space(_: &std::path::Path) -> Option<u64> {
        None
    }

    pub fn agrees(_: &str) -> bool {
        true
    }

    pub fn show_while(_: bool, work: impl FnOnce() -> Step<()> + Send + 'static) -> Step<bool> {
        work().map(|()| true)
    }
}

#[cfg(windows)]
mod window {
    use super::{DONE, Step, TEXT};
    use crate::words::t;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{CreateFontW, UpdateWindow};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW};
    use windows_sys::Win32::UI::Controls::{ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx, PBM_SETPOS, PBM_SETRANGE32};
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Endet das Programm, enden auch die Compiler, die es gestartet hat.
    pub fn alone() {
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: eine Zahlentabelle, deren Größe dabeisteht. Der Griff bleibt mit Absicht offen, bis das Programm endet.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32);
            AssignProcessToJobObject(job, windows_sys::Win32::System::Threading::GetCurrentProcess());
        }
    }

    pub fn free_space(folder: &std::path::Path) -> Option<u64> {
        use std::os::windows::ffi::OsStrExt;
        let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0;
        // SAFETY: ein mit 0 beendeter Text und eine Zahl.
        let known = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (known != 0).then_some(free)
    }

    pub fn agrees(question: &str) -> bool {
        // SAFETY: zwei mit 0 beendete Texte.
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(question).as_ptr(), wide("Fragile Dreams").as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
    }

    pub fn choose_image() -> Option<PathBuf> {
        let title = wide(t("Fragile Dreams: Wähle dein Disc-Abbild", "Fragile Dreams: choose your disc image"));
        let filter = wide(&format!("{}\0*.rvz;*.wia;*.wbfs;*.iso;*.ciso\0", t("Wii-Abbilder", "Wii disc images")));
        let mut file = vec![0u16; 4096];
        let mut ask = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrTitle: title.as_ptr(),
            Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
            // SAFETY: lauter Zahlen und Zeiger, null heißt „nicht angegeben“.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: alle Zeiger gelten bis nach dem Aufruf.
        (unsafe { GetOpenFileNameW(&mut ask) } != 0).then(|| {
            let end = file.iter().position(|&c| c == 0).unwrap_or(0);
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&file[..end]).into()
        })
    }

    static CLOSED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn handle(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if message == WM_CLOSE {
            CLOSED.store(true, Relaxed);
            return 0;
        }
        // SAFETY: Windows' eigene Werte weitergegeben.
        unsafe { DefWindowProcW(window, message, w, l) }
    }

    /// Zeigt den Fortschritt, solange `work` läuft (`hidden`: ein Testlauf, das Fenster liegt neben dem Bildschirm). Schließt der Spieler das Fenster, endet das Programm; Angefangenes kommt beim nächsten Start neu.
    pub fn show_while(hidden: bool, work: impl FnOnce() -> Step<()> + Send + 'static) -> Step<bool> {
        let working = std::thread::Builder::new().name("setup".into()).stack_size(64 << 20).spawn(work).map_err(|e| e.to_string())?;
        // SAFETY: ein gewöhnliches Fenster, das nur dieser Thread anfasst; alle Texte leben bis zum Ende der Funktion.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let class = wide("FragileDreamsSetup");
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_PROGRESS_CLASS });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(handle), hInstance: module, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW), hbrBackground: 16 as _, ..std::mem::zeroed() });
            // In der Größe, die der Spieler für Windows eingestellt hat.
            let dpi = GetDpiForSystem() as i32;
            let s = |points: i32| points * dpi / 96;
            let (width, height) = (s(520), s(150));
            let (x, y) = (if hidden { -4000 } else { (GetSystemMetrics(SM_CXSCREEN) - width) / 2 }, (GetSystemMetrics(SM_CYSCREEN) - height) / 2);
            let make = |class: &[u16], text: &str, style: u32, [x, y, w, h]: [i32; 4], parent: HWND| CreateWindowExW(0, class.as_ptr(), wide(text).as_ptr(), style, x, y, w, h, parent, std::ptr::null_mut(), module, std::ptr::null());
            let window = make(&class, t("Fragile Dreams wird eingerichtet", "Setting up Fragile Dreams"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, [x, y, width, height], std::ptr::null_mut());
            let label = make(&wide("STATIC"), "", WS_CHILD | WS_VISIBLE, [s(20), s(20), width - s(60), s(24)], window);
            let bar = make(&wide("msctls_progress32"), "", WS_CHILD | WS_VISIBLE, [s(20), s(52), width - s(60), s(22)], window);
            let font = CreateFontW(-s(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            SendMessageW(label, WM_SETFONT, font as usize, 1);
            SendMessageW(bar, PBM_SETRANGE32, 0, 1000);
            ShowWindow(window, if hidden { SW_SHOWNOACTIVATE } else { SW_SHOW });
            UpdateWindow(window);
            let mut shown = "";
            while !working.is_finished() {
                let mut message = std::mem::zeroed();
                while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if CLOSED.load(Relaxed) {
                    return Ok(false);
                }
                let text = *TEXT.lock().unwrap();
                if text != shown {
                    shown = text;
                    SetWindowTextW(label, wide(text).as_ptr());
                }
                SendMessageW(bar, PBM_SETPOS, DONE.load(Relaxed) as usize, 0);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            DestroyWindow(window);
        }
        working.join().unwrap_or_else(|_| Err(t("Die Einrichtung ist abgestürzt, siehe log.txt.", "The setup crashed, see log.txt.").into())).map(|()| true)
    }
}

/// Sagt dem Spieler, warum es nicht weitergeht.
#[cfg(windows)]
pub fn complain(why: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    // SAFETY: zwei mit 0 beendete Texte.
    unsafe { MessageBoxW(std::ptr::null_mut(), window::wide(why).as_ptr(), window::wide("Fragile Dreams").as_ptr(), MB_ICONERROR) };
}

#[cfg(not(windows))]
pub fn complain(_: &str) {}

/// Ein Programm ohne Konsole hat keine Ausgabe: Dann schreibt es nach `log.txt`.
#[cfg(windows)]
pub fn keep_log(data: &Path) {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, SetStdHandle};
    // SAFETY: der Griff der Datei bleibt bis zum Ende des Programms offen.
    unsafe {
        if GetStdHandle(STD_ERROR_HANDLE).is_null() && let Ok(file) = std::fs::File::create(data.join("log.txt")) {
            SetStdHandle(STD_ERROR_HANDLE, file.into_raw_handle() as _);
        }
    }
}

/// Hält fest, dass das Programm mit diesem Datenordner läuft: Ein zweites würde bei der Einrichtung dazwischenschreiben.
#[cfg(windows)]
pub fn only_one(data: &Path) -> Step<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARING_VIOLATION: i32 = 32;
    match std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(data.join(".running")) {
        // (Offen bis zum Ende des Programms.)
        Ok(file) => std::mem::forget(file),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => return Err(t("Fragile Dreams läuft schon.", "Fragile Dreams is already running.").into()),
        Err(_) => {}
    }
    Ok(())
}

/// Vor dem ersten Fenster: Texte und Bild scharf, auch mit vergrößerter Anzeige.
#[cfg(windows)]
pub fn sharp_windows() {
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    // SAFETY: ein fester Wert von Windows.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
