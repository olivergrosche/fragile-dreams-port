//! Fragile Dreams nativ. `fragiledreams [ABBILD] [--data ORDNER] [--disc ORDNER] [--seconds N] [--press SKRIPT] [--mute] [--hidden]`
//! Aufbau nach lo12-recomp und FaceShip (GPL-3.0). `--seconds` beendet von selbst und schreibt jede Sekunde ein Bild nach `shots`.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod aim;
#[cfg(target_os = "android")]
mod android;
mod code;
mod hooks;
mod keys;
mod menu;
mod mods;
mod options;
mod qol;
mod remote;
mod save;
mod script;
mod setup;
mod sound;
mod speaker;
#[cfg(windows)]
mod start;
mod steer;
#[cfg(windows)]
mod theme;
mod words;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use wii_hw::{GuestOs, Paths, Surround, boot};
use wii_runtime::Mem;

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;

const TITLE: &str = "Fragile Dreams";
const MAIN_THREAD_STACK: usize = 256 << 20;
const GUEST_OS: GuestOs = GuestOs { dispatch_interrupt: 0x801b_1710, decrementer_callback: 0x801a_c0e0 };
static FRAMES: AtomicU64 = AtomicU64::new(0);
static DRAWS: AtomicU64 = AtomicU64::new(0);

const GAME: wii_game::Game = wii_game::Game { title: TITLE, program: "fragiledreams", app_id: "fragiledreams", versions: &["R2GP99"], discord: None };

/// So viele Halbbilder zeigt das Spiel jedes Bild: 2 sind 30 Bilder/s.
const FIELDS_A_PICTURE: u32 = 0x8041_2268;

/// Wann die Konsole ein Bild zeigen würde. Das Spiel gibt es mal kurz vor, mal kurz nach einem Halbbildwechsel ab, und der nächste
/// Wechsel danach springt um ein Halbbild: Das Bild stand dann 50 statt 33 ms. Auf der Konsole wartet das Spiel so lange, dass
/// die Abstände gleich bleiben.
#[derive(Default)]
struct Pace {
    last: Option<Instant>,
}

impl Pace {
    fn due(&mut self, next: Option<Instant>, fields: u32) -> Option<Instant> {
        const FIELD: f64 = 1.001 / 60.0;
        let next = next?;
        let due = match self.last {
            Some(last) if (1..=4).contains(&fields) => {
                let even = last + Duration::from_secs_f64(FIELD * f64::from(fields));
                // (Nie mehr als ein Halbbild später: Sonst liefe das Bild dem Spiel hinterher.)
                let early = even.saturating_duration_since(next).as_secs_f64();
                if (0.2 * FIELD..1.2 * FIELD).contains(&early) {
                    even
                } else {
                    next
                }
            }
            _ => next,
        };
        self.last = Some(due);
        Some(due)
    }
}

struct Options {
    data: PathBuf,
    disc: PathBuf,
    /// Das Abbild für die Einrichtung (`--image`, oder auf das Programm gezogen).
    image: Option<PathBuf>,
    seconds: Option<u64>,
    press: Option<script::Script>,
    mute: bool,
    hidden: bool,
    windowed: bool,
    /// Zeigt die Touch-Bedienung immer, auch mit Pad.
    touch: bool,
    /// Schreibt den Ton des Spiels in eine WAV-Datei.
    sound_file: Option<PathBuf>,
    lines: Option<u32>,
    /// Aus `optionen.ini`.
    comfort: options::Options,
}

fn options() -> AnyResult<Options> {
    // Von Haus aus liegt alles neben dem Programm.
    let home = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("data"))).unwrap_or_else(|| "data".into());
    let mut o = Options { disc: home.join("game"), data: home, image: None, seconds: None, press: None, mute: false, hidden: false, windowed: false, touch: false, sound_file: None, lines: None, comfort: Default::default() };
    #[cfg(target_os = "android")]
    let mut args = {
        android::arguments().into_iter()
    };
    #[cfg(not(target_os = "android"))]
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--mute" => o.mute = true,
            "--hidden" => o.hidden = true,
            "--touch" => o.touch = true,
            "--fenster" | "--windowed" => o.windowed = true,
            _ if !flag.starts_with("--") => o.image = Some(flag.into()),
            _ => {
                let value = args.next().ok_or_else(|| format!("{flag}: a value is missing"))?;
                match flag.as_str() {
                    "--data" => o.data = value.into(),
                    "--disc" => o.disc = value.into(),
                    "--image" => o.image = Some(value.into()),
                    "--seconds" => o.seconds = Some(value.parse()?),
                    "--press" => o.press = Some(value.parse()?),
                    "--ton" => o.sound_file = Some(value.into()),
                    "--lines" => o.lines = Some(value.parse()?),
                    _ => return Err(format!("unknown: {flag}").into()),
                }
            }
        }
    }
    o.comfort = options::Options::read(&o.data);
    o.comfort.always_touch = o.touch;
    words::choose(o.comfort.language);
    Ok(o)
}

#[cfg(not(target_os = "android"))]
fn main() -> AnyResult<()> {
    #[cfg(windows)]
    setup::sharp_windows();
    play().inspect_err(|e| {
        eprintln!("[error] {e}");
        if !std::env::args().any(|flag| flag == "--hidden") {
            setup::complain(&e.to_string());
        }
    })
}

/// (Android fängt in `android.rs` an.)
fn play() -> AnyResult<()> {
    wii_game::set(GAME);
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut o = options()?;
    let (data, disc) = (o.data.clone(), o.disc.clone());
    std::fs::create_dir_all(data.join("shots")).map_err(|e| {
        format!("{}\n{}: {e}", words::t("Hier lässt sich nichts speichern. Lege das Programm in einen eigenen Ordner.", "Nothing can be saved here. Put the program into a folder of your own."), data.display())
    })?;
    #[cfg(windows)]
    {
        setup::only_one(&data)?;
        setup::keep_log(&data);
    }
    mods::look(&data, &disc);
    // `FD_START`: das Startfenster auch in einem Testlauf.
    #[cfg(windows)]
    if std::env::var_os("FD_CODE").is_none() {
        let stay = !o.hidden && o.press.is_none() && o.seconds.is_none() || std::env::var_os("FD_START").is_some();
        if (o.image.is_some() || setup::needed(&disc, &data) || stay && o.comfort.start_window) && !start::run(o.image.clone(), &disc, &data, o.hidden, stay, &mut o.comfort)? {
            return Ok(());
        }
    }
    #[cfg(not(any(windows, target_os = "android")))]
    if std::env::var_os("FD_CODE").is_none() && (o.image.is_some() || setup::needed(&disc, &data)) && !setup::run(o.image.clone(), &disc, &data, o.hidden)? {
        return Ok(());
    }
    // `FD_LOG=2`: auch jede Datei, die das Spiel liest.
    if let Some(level) = std::env::var("FD_LOG").ok().and_then(|n| n.parse().ok()) {
        wii_hw::diag::VERBOSITY.store(level, Ordering::Relaxed);
    }
    let mut dol = wii_dol::Dol::parse(std::fs::read(disc.join("sys/main.dol"))?)?;
    let translation = mods::chosen(&o.comfort.translation);
    let language = if translation.is_some() { words::TRANSLATION } else { o.comfort.language };
    words::choose(language);
    if let Some(folder) = translation {
        if let Some(theirs) = mods::program(&folder, &dol) {
            dol = theirs;
        }
        wii_hw::mods::set(vec![folder]);
    }
    let (boot_bin, bi2_bin, fst_bin, ios) = boot::read_boot_files(&disc)?;
    eprintln!("[spiel] {} IOS {ios:?}", String::from_utf8_lossy(&boot_bin[..6]));
    wii_hw::crash::install(wii_hw::crash::Config { dir: data.join("crashes"), version: env!("CARGO_PKG_VERSION").into(), settings: String::new() }, None);
    wii_render::on_failure(wii_hw::crash::report_error);
    clear_leftovers(&data.join("nand/tmp"));
    if let Err(e) = save::keep(&data) {
        eprintln!("[error] der Spielstand ließ sich nicht sichern: {e}");
    }
    let mem = Mem::new();
    wii_hw::crash::attach_memory(mem);
    for section in &dol.sections {
        mem.write_bytes(section.address, dol.section_bytes(section));
    }
    let ios_version = ios.ok_or("tmd.bin names no IOS")?;
    boot::setup(mem, &boot::BootImage { boot_bin: &boot_bin, bi2_bin: &bi2_bin, fst_bin: &fst_bin, ios_version });
    wii_hw::mods::write_memory(mem, wii_hw::mods::memory());
    code::load(&data.join("code"))?;
    let _ = wii_hw::EXIT.set(wii_render::exit);
    aim::LEAVE_THE_MOUSE.store(o.hidden, std::sync::atomic::Ordering::Relaxed);
    wii_render::pause::set_pause_menu(Box::new(menu::Menu::new(data.clone(), o.comfort.clone(), o.mute, o.hidden)));
    let (display, mut sink) = wii_render::create(window(&o))?;
    // Die Sprache der Konsole wählt die Texte.
    let paths = Paths { disc, nand: data.join("nand"), save_backups: None, language: Some(words::console(language)), surround: Surround::Off };
    #[cfg(target_os = "android")]
    if std::env::var_os("FD_KERNE").is_none_or(|v| v != "0") {
        let _ = wii_hw::GRAPHICS_THREAD.set(android::on_the_fastest_cores);
    }
    wii_hw::install(mem, GUEST_OS, paths, || {})?;
    sound::start(if o.mute { 0.0 } else { 1.0 }, o.sound_file.as_deref())?;
    o.comfort.apply(o.mute);
    wii_input::touch::set_camera(true);
    wii_input::touch::set_spin_word(words::t("Ohr", "Ear"));
    wii_input::touch::set_cross_words([words::t("Ich", "Me"), words::t("Tasche", "Bag"), words::t("Karte", "Map"), words::t("Waffe", "Arm")]);
    wii_input::configure(o.comfort.settings().input);
    if o.press.is_some() || o.hidden {
        script::take_over();
    }
    if let Some(file) = std::env::var_os("FD_STEUER") {
        steer::start(file.into(), mem);
    }
    let mut pace = Pace::default();
    wii_hw::set_frame_sink(Box::new(move |mut frame| {
        frame.due = pace.due(wii_hw::next_field(), mem.r32(FIELDS_A_PICTURE));
        FRAMES.store(frame.picture, Ordering::Relaxed);
        let draws = frame.commands.iter().filter(|c| matches!(c, wii_hw::gx::Command::Draw(_))).count();
        DRAWS.fetch_add(draws as u64, Ordering::Relaxed);
        // `FD_DRAWS=1500`: was in diesem und den nächsten acht Bildern gezeichnet wird.
        if let Some(first) = std::env::var("FD_DRAWS").ok().and_then(|n| n.parse::<u64>().ok()).filter(|n| (*n..n + 9).contains(&frame.picture)) {
            eprintln!("[bild {}] {} Zeichnungen, {} neue Texturen, seit Anfang {}", frame.picture, draws, frame.uploads.len(), frame.picture - first);
            // (Zeichnungen zusammengefasst; einzeln nur, was eine Bildkopie liest.)
            let mut run = 0;
            for command in &frame.commands {
                match command {
                    wii_hw::gx::Command::Draw(d) => match d.textures.iter().find(|t| t.id >> 63 != 0) {
                        Some(copy) => eprintln!("    {run} davor, dann liest {} Ecken Kopie …{}, blend {:#x}", d.index_count, copy.id & 0xffff, d.state.blend),
                        None => run += 1,
                    },
                    other => eprintln!("    nach {run}: {other:?}"),
                }
            }
            for t in &frame.uploads {
                eprintln!("    neue Textur {} {}x{}", t.id, t.width, t.height);
            }
        }
        sink(frame);
    }));
    #[cfg(target_os = "android")]
    android::feel_the_tablet();
    wii_hw::set_field_gate(wii_render::frames_full);
    std::thread::Builder::new().name("guest main".into()).stack_size(MAIN_THREAD_STACK).spawn(move || {
        #[cfg(target_os = "android")]
        if std::env::var_os("FD_KERNE").is_none_or(|v| v != "0") {
            android::on_the_fastest_cores();
        }
        wii_hw::run_main_thread(dol.entry);
        eprintln!("ENDE: das Spiel ist zurückgekehrt");
        wii_render::exit(2);
    })?;
    std::thread::spawn(move || {
        for second in 1.. {
            std::thread::sleep(Duration::from_secs(1));
            eprintln!("[{second:3} s] Bilder {} Zeichnungen {}", FRAMES.load(Ordering::Relaxed), DRAWS.load(Ordering::Relaxed));
            if let Some(script) = &o.press {
                script.second(second);
            }
            // Hilfe bei Hängern: wo steht jeder Thread?
            if std::env::var("FD_THREADS").is_ok_and(|at| at.split(',').any(|s| s.parse() == Ok(second))) {
                wii_hw::diag::dump_threads(mem);
            }
            // `FD_SHOTS=5`: nur alle fünf Sekunden ein Bild, 0 für keines.
            let every = std::env::var("FD_SHOTS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
            if o.seconds.is_some() && every > 0 && second % every == 0 {
                wii_render::shoot(data.join(format!("shots/{second:03}.png")));
            }
            if o.seconds == Some(second) {
                wii_hw::finish_saving();
                eprintln!("ENDE: Zeit um");
                wii_render::exit(0);
            }
        }
    });
    display.run()
}

/// Löscht die Dateien in `/tmp` der Konsole. Das Spiel legt seinen Spielstand erst dort an und verschiebt ihn dann. Endet das Programm
/// dazwischen, bleibt der Rest liegen, und jedes weitere Speichern scheitert daran, auch nach einem Neustart.
fn clear_leftovers(folder: &std::path::Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => clear_leftovers(&entry.path()),
            Ok(_) => match std::fs::remove_file(entry.path()) {
                Ok(()) => eprintln!("[spiel] Rest eines abgebrochenen Speicherns entfernt: {}", entry.path().display()),
                Err(e) => eprintln!("[error] {}: {e}", entry.path().display()),
            },
            Err(_) => {}
        }
    }
}

/// Was die Basis vom Programm wissen will. Das Menü ist unser eigenes, also zählt nur das Ende: Ein Speichern wird erst fertig.
struct Host;

impl wii_render::MenuHost for Host {
    fn apply(&self, _: &wii_settings::Settings, _: &wii_settings::Settings) {}
    fn play_sound(&self, _: &std::sync::Arc<[f32]>, _: f32, _: f32) {}
    fn audio_devices(&self) -> Vec<String> {
        Vec::new()
    }
    fn audio_status(&self) -> (bool, String) {
        (true, String::new())
    }
    fn before_exit(&self) {
        save::wait_until_done(|| {});
    }
    fn before_background(&self, draw: &mut dyn FnMut()) {
        save::wait_until_done(draw);
    }
}

fn window(o: &Options) -> wii_render::Options {
    use wii_settings::{Vsync, WindowMode};
    let between = o.comfort.smooth;
    wii_render::Options {
        title: TITLE.into(),
        settings: wii_render::Settings {
            aspect: 16.0 / 9.0,
            lines: Some(o.lines.unwrap_or(o.comfort.lines)),
            msaa: 1,
            anisotropy: 8,
            vsync: if o.hidden && !between { Vsync::Off } else { Vsync::On },
            interpolate: between,
            frame_cap: o.comfort.settings().graphics.framerate_cap,
            frame_cap_custom: o.comfort.settings().graphics.framerate_custom,
            dump: std::env::var("FD_BILDER").ok().and_then(|what| {
                // `FD_BILDER=ordner,900,960`: jedes gezeigte Bild dieser Nummern als PNG (mit WII_DUMP_SHOWN). Mit `,0.5`: jedes Spielbild halb dazwischen und im Original.
                let mut parts = what.split(',');
                Some(wii_render::Dump { dir: parts.next()?.into(), every: 1, from: parts.next()?.parse().ok()?, to: parts.next()?.parse().ok(), blend: parts.next().and_then(|t| t.parse().ok()), steps: if what.matches(',').count() > 2 { vec![1.0] } else { Vec::new() } })
            }),
            cache_dir: Some(o.data.join("cache")),
            ..wii_render::example_settings()
        },
        aspect_from_window: false,
        display: wii_settings::DisplaySettings { window_mode: if !o.comfort.full_screen || o.windowed || o.hidden { WindowMode::Windowed } else { WindowMode::Borderless }, width: if o.hidden { 1280 } else { 1600 }, height: if o.hidden { 720 } else { 900 }, ..Default::default() },
        validation: false,
        background: o.hidden,
        overlay: Default::default(),
        game_files: o.disc.join("files"),
        vr: None,
        settings_file: None,
        start_settings: Some(o.comfort.settings()),
        hd_keys: None,
        hd_pack_built: false,
        texture_pack_files: None,
        menu_host: Some(wii_render::MenuHostRef(std::sync::Arc::new(Host))),
        hdr_calibration: false,
        early_start: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_ended_save_left_behind_goes_and_the_folders_stay() {
        let folder = std::env::temp_dir().join(format!("fd-tmp-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("sys")).unwrap();
        std::fs::write(folder.join("sys/Fragile.sav"), b"").unwrap();
        clear_leftovers(&folder);
        assert!(folder.join("sys").is_dir() && !folder.join("sys/Fragile.sav").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn pictures_keep_their_distance_when_the_game_hands_them_over_around_a_field() {
        let start = Instant::now();
        let field = |n: f64| start + Duration::from_secs_f64(n * 1.001 / 60.0);
        let mut pace = Pace::default();
        // Der Wechsel nach der Abgabe: mal ein Halbbild früher, mal später.
        let next = [2.0, 5.0, 6.0, 8.0, 11.0, 12.0, 14.0];
        let due: Vec<_> = next.iter().map(|&n| pace.due(Some(field(n)), 2).unwrap()).collect();
        for pair in due[1..].windows(2) {
            assert!((pair[1] - pair[0]).as_secs_f64() - 2.0 * 1.001 / 60.0 < 1e-6, "{pair:?}");
        }
        // Eine echte Pause bleibt eine, und schnellere Bilder werden nicht aufgehalten.
        assert_eq!(pace.due(Some(field(30.0)), 2), Some(field(30.0)));
        assert_eq!(pace.due(Some(field(31.0)), 1), Some(field(31.0)));
    }
}
