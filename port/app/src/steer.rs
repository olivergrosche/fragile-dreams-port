//! Bedienung eines laufenden Spiels für Tests: `FD_STEUER=DATEI`. Jede Zeile, die an die Datei angehängt wird, ist ein
//! Schritt wie bei `--press` (`A`, `lean0/1`, `_B`, `tempo3`), `warte 500` (Millisekunden) oder `bild PFAD`.

use crate::script::{Step, hand_over};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;
use wii_settings::{Key, MouseButton, PadAxis, PadButton};

static CALLS: std::sync::Mutex<Vec<Vec<u32>>> = std::sync::Mutex::new(Vec::new());

pub fn calls(c: &mut wii_runtime::Cpu) {
    for call in std::mem::take(&mut *CALLS.lock().unwrap()) {
        let Some((&address, arguments)) = call.split_first() else { continue };
        eprintln!("[ruf] {address:08x} -> {:08x}", crate::qol::call(c, address, arguments));
    }
}

static MEM: std::sync::OnceLock<wii_runtime::Mem> = std::sync::OnceLock::new();

pub fn start(file: PathBuf, mem: wii_runtime::Mem) {
    let _ = MEM.set(mem);
    std::thread::spawn(move || {
        let mut at = 0;
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let Ok(mut open) = std::fs::File::open(&file) else { continue };
            if open.seek(SeekFrom::Start(at)).is_err() {
                continue;
            }
            let mut lines = BufReader::new(open);
            let mut line = String::new();
            while lines.read_line(&mut line).is_ok_and(|n| n > 0) && line.ends_with('\n') {
                at += line.len() as u64;
                run(line.trim());
                line.clear();
            }
        }
    });
}

fn run(line: &str) {
    match line.split_once(' ') {
        Some(("warte", time)) => std::thread::sleep(Duration::from_millis(time.parse().unwrap_or(0))),
        // `lies 80440550 4`: so viele Wörter aus dem Speicher des Spiels. `setz 80440550 ffffffff`: ein Wort dorthin.
        Some(("lies", what)) => {
            let mut parts = what.split(' ');
            let at = parts.next().and_then(|at| u32::from_str_radix(at, 16).ok());
            let count = parts.next().and_then(|n| n.parse().ok()).unwrap_or(1);
            if let (Some(at), Some(mem)) = (at, MEM.get()) {
                let words: Vec<String> = (0..count).map(|i| format!("{:08x}", mem.r32(at + 4 * i))).collect();
                eprintln!("[lies] {at:08x}: {}", words.join(" "));
            }
        }
        Some(("setz", what)) => {
            let mut parts = what.split(' ').filter_map(|v| u32::from_str_radix(v, 16).ok());
            if let (Some(at), Some(value), Some(mem)) = (parts.next(), parts.next(), MEM.get()) {
                mem.w32(at, value);
            }
        }
        // `ruf 800e629c 80440598 0 1`: ruft eine Funktion des Spiels beim nächsten Bild auf.
        Some(("ruf", what)) => CALLS.lock().unwrap().push(what.split(' ').filter_map(|v| u32::from_str_radix(v, 16).ok()).collect()),
        // `datei 92bc1520 46000 ../work/y.bin`: so viele Bytes in eine Datei.
        Some(("datei", what)) => {
            let mut parts = what.split(' ');
            let mut hex = || parts.next().and_then(|v| u32::from_str_radix(v, 16).ok());
            if let (Some(at), Some(size), Some(mem)) = (hex(), hex(), MEM.get()) {
                let written = parts.next().zip(mem.bytes(at, size)).map(|(path, bytes)| std::fs::write(path, bytes));
                eprintln!("[datei] {at:08x}: {written:?}");
            }
        }
        // `pad RightStickX=1 South=1`: ein Pad, an dem nur das gedrückt ist; `pad` allein lässt alles los.
        // `taste KeyW 1`, `maus 0.5/0.2`, `knopf Left 1`: Tastatur und Maus, ohne Pad.
        Some(("pad", what)) => {
            let mut pad = wii_input::Pad::default();
            for (name, value) in what.split(' ').filter_map(|part| part.split_once('=')) {
                let value: f32 = value.parse().unwrap_or(0.0);
                match (PadAxis::from_name(name), PadButton::from_name(name)) {
                    (Some(axis), _) => pad.set_axis(axis, value),
                    (_, Some(button)) => pad.set_button(button, value != 0.0),
                    _ => eprintln!("[steuer] kein Teil eines Pads: {name}"),
                }
            }
            hand_over(Some(pad));
        }
        Some(("taste", what)) => {
            hand_over(None);
            match what.split_once(' ').and_then(|(name, down)| Some((Key::from_name(name)?, down == "1"))) {
                Some((key, down)) => wii_input::key(key, down),
                None => eprintln!("[steuer] keine Taste: {what}"),
            }
        }
        Some(("knopf", what)) => {
            hand_over(None);
            if let Some((button, down)) = what.split_once(' ').and_then(|(name, down)| Some((MouseButton::from_name(name)?, down == "1"))) {
                wii_input::mouse_button(button, down);
            }
        }
        Some(("maus", what)) => {
            hand_over(None);
            if let Some(Step::Point(at)) = Step::parse(what) {
                wii_input::cursor(Some(at));
            }
        }
        // `blick 300 0`: Die gehaltene Maus geht so viele Punkte nach rechts und unten.
        Some(("blick", by)) => {
            hand_over(None);
            let by: Vec<f32> = by.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            if let [x, y] = by[..] {
                crate::aim::push_the_mouse([x, y]);
            }
        }
        // `dreh 0 -0.5 0`: So schnell (rad/s) dreht sich das Gerät um rechts, oben und zum Spieler; `dreh aus` nimmt den Sensor weg.
        Some(("dreh", by)) => {
            let by: Vec<f32> = by.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            let gyro = <[f32; 3]>::try_from(by).ok();
            wii_input::device_motion(gyro.map(|gyro| wii_input::motion::Motion { gyro: Some(gyro), accel: Some([0.0, 1.0, 0.0]), touch: None, trackball: false }));
        }
        Some(("bild", path)) => wii_render::shoot(path.into()),
        _ if line == "home" => crate::remote::HOME.store(true, std::sync::atomic::Ordering::Relaxed),
        _ => match Step::parse(line) {
            Some(step) => {
                step.play(Duration::from_millis(120));
                std::thread::sleep(Duration::from_millis(80));
            }
            None => eprintln!("[steuer] unbekannt: {line}"),
        },
    }
}
