//! „Jetzt speichern“ und das Laden davon. Das Spiel speichert nur am Lagerfeuer und setzt beim Laden nach der Etappe dort ab. Hier läuft
//! dieselbe Speicheraufgabe auf einem eigenen Platz, und Karte und Eingang kommen in Felder, die das Spiel beim Laden ohnehin leert.

use crate::code::original;
use crate::qol::call;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use wii_runtime::{Cpu, GuestFn, Mem};

pub const HOOKS: [(&str, GuestFn); 3] = [("load_options", hle_load_options), ("change_map", hle_change_map), ("load_slot", hle_load_slot)];

/// Die Spieldaten, wie sie auch in der Speicherdatei stehen: zuerst die Karte.
const GAME: u32 = 0x8031_7940;
/// Diese Felder leert das Spiel beim Laden (80018678). In einem Stand von hier stehen darin Zeichen, Eingang und Etappe.
const MARK: u32 = 0x04;
const ENTRANCE: u32 = 0x0C;
const STAGE_KEPT: u32 = 0x10;
/// (Im laufenden Spiel stehen an den beiden letzten das Skript der Karte und das laufende Ereignis.)
const SCRIPT: u32 = ENTRANCE;
const EVENT: u32 = STAGE_KEPT;
/// Die Etappe: das zuletzt erreichte Lagerfeuer. Ein Platz mit 0 gilt dem Spiel als leer.
const STAGE: u32 = 0x730;
/// „FDP1“
const OURS: u32 = 0x4644_5031;

const TASK: u32 = 0x8032_7680;
/// Darin: ob sie arbeitet, wo die gelesene Datei liegt und wie weit sie ist.
const TASK_WORKS: u32 = TASK + 0x1C;
const FILE: u32 = TASK + 0x1_0000 - 0xF20;
const STATE: u32 = TASK + 0x1_0000 - 0xEA0;
const READY: u32 = 0x1F;
const WRONG: u32 = 0x20;

const SLOTS: u32 = 5;
const SAVE: &str = "nand/title/00010000/52324750/data/Fragile.sav";

/// Wie „Jetzt speichern“ steht. Die Zahl zählt die Bilder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saving {
    Idle,
    Asked(u32),
    Reading(u32),
    /// Dazu der Platz.
    Writing(u32, u32),
    /// Auf diesem Platz.
    Done(u32),
    /// Man spielt gerade nicht: Szene, Menü, Lagerfeuer.
    NotNow,
    Failed,
}

static SAVING: Mutex<Saving> = Mutex::new(Saving::Idle);
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Wie es ausging, und der Spieler hat es noch nicht gesehen: Dafür geht ein Fenster auf.
pub static UNSEEN: AtomicBool = AtomicBool::new(false);
/// Die Datei, wie sie für diesen Vorgang gelesen wurde. Steht dort eine andere, speichert inzwischen das Spiel selbst.
static BUFFER: AtomicU32 = AtomicU32::new(0);
/// Wann der letzte Vorgang fertig war.
static ENDED: Mutex<Option<Instant>> = Mutex::new(None);
/// Karte und Eingang, durch den man zuletzt kam.
static CAME: Mutex<(u32, u32)> = Mutex::new((0, 0));
/// Wo der eben geladene Stand weitergeht.
static RESUME: Mutex<Option<(u32, u32)>> = Mutex::new(None);

pub fn saving() -> Saving {
    *SAVING.lock().unwrap()
}

impl Saving {
    pub fn runs(self) -> bool {
        matches!(self, Saving::Asked(_) | Saving::Reading(_) | Saving::Writing(..))
    }
}

/// Das Menü geht auf: Was vor über einer Minute geschah, gilt nicht mehr als Antwort.
pub fn forget_the_old() {
    let old = ENDED.lock().unwrap().is_none_or(|at| at.elapsed() > Duration::from_secs(60));
    let mut saving = SAVING.lock().unwrap();
    if old && !saving.runs() {
        *saving = Saving::Idle;
    }
}

/// Vor dem Beenden: Das Spiel läuft weiter, bis ein begonnenes Speichern fertig ist. `meanwhile` nimmt ihm die Bilder ab.
pub fn wait_until_done(mut meanwhile: impl FnMut()) {
    let since = Instant::now();
    if saving().runs() {
        wii_runtime::clock::set_held(false);
        while saving().runs() && since.elapsed() < Duration::from_secs(8) {
            meanwhile();
            std::thread::sleep(Duration::from_millis(5));
        }
        eprintln!("[komfort] vor dem Beenden: {:?} nach {} ms", saving(), since.elapsed().as_millis());
    }
    wii_hw::finish_saving_while(meanwhile);
}

/// Was auf einem Platz liegt, für die Auswahl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// Tag, Monat, Jahr, Stunde, Minute.
    pub when: [u32; 5],
    pub level: u32,
    pub seconds: u32,
    /// Von „Jetzt speichern“, sonst vom Lagerfeuer.
    pub ours: bool,
}

/// Die fünf Plätze, wie sie auf der Platte liegen; `None` ist leer.
pub fn slots(data: &Path) -> [Option<Kept>; SLOTS as usize] {
    let file = std::fs::read(data.join(SAVE)).unwrap_or_default();
    std::array::from_fn(|i| kept(&file, i as u32 + 1))
}

fn kept(file: &[u8], slot: u32) -> Option<Kept> {
    let word = |at: u32| file.get(at as usize..at as usize + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let at = block(0, slot);
    if word(at + HEAD_STAGE)? == 0 {
        return None;
    }
    // Die Uhr der Wii: Takte seit dem 1.1.2000.
    let ticks = u64::from(word(at + 0x80)?) << 32 | u64::from(word(at + 0x84)?);
    let minutes = ticks / 60_750_000 / 60;
    let [day, month, year] = date((minutes / 1440) as i64);
    Some(Kept {
        when: [day, month, year, (minutes / 60 % 24) as u32, (minutes % 60) as u32],
        level: word(at + 0x8C)?,
        seconds: word(at + 0x98)? / 60,
        ours: word(at + DATA + MARK)? == OURS,
    })
}

/// Tag, Monat und Jahr, so viele Tage nach dem 1.1.2000.
fn date(days: i64) -> [u32; 3] {
    // (Gerechnet ab dem 1. März 2000: Dann steht der Schalttag am Ende des Jahres.)
    let days = days - 60 + 146_097;
    let era = days / 146_097;
    let day = days % 146_097;
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let rest = day - (365 * year + year / 4 - year / 100);
    let month = (5 * rest + 2) / 153;
    let (d, m) = (rest - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    [d as u32, m as u32, (1600 + 400 * era + year + i64::from(m <= 2)) as u32]
}

/// Der Platz, der in der Auswahl zuerst dran ist: der zuletzt so benutzte, sonst ein freier.
pub fn likely(slots: &[Option<Kept>; SLOTS as usize]) -> u32 {
    let newest = |k: &Kept| [k.when[2], k.when[1], k.when[0], k.when[3], k.when[4]];
    (1..=SLOTS).filter_map(|n| slots[n as usize - 1].filter(|k| k.ours).map(|k| (newest(&k), n))).max().map(|(_, n)| n).or_else(|| (1..=SLOTS).rev().find(|&n| slots[n as usize - 1].is_none())).unwrap_or(1)
}

/// Der gewählte Platz.
static CHOSEN: AtomicU32 = AtomicU32::new(0);
/// Dort liegt schon etwas, und der Spieler will es überschreiben.
static OVERWRITE: AtomicBool = AtomicBool::new(false);

/// Speichert auf diesem Platz, sobald das Spiel weiterläuft.
pub fn save_now(folder: &Path, slot: u32, overwrite: bool) {
    let mut saving = SAVING.lock().unwrap();
    if !saving.runs() {
        *FOLDER.lock().unwrap() = Some(folder.into());
        CHOSEN.store(slot, Relaxed);
        OVERWRITE.store(overwrite, Relaxed);
        *saving = Saving::Asked(0);
    }
}

/// Karten, auf denen man spielt. (505a ist das Lagerfeuer, 505d der Titel, 506b das Ende.)
fn a_place(map: u32) -> bool {
    (0x6000_5001..0x6000_505A).contains(&map) || map == 0x6000_50AC
}

/// Ob man sich frei bewegen kann: kein Ereignis, eine Kamera, Leben, und der Eingang ist bekannt.
fn plays(c: &mut Cpu) -> bool {
    const PLAYER: u32 = 0x8030_9BC0;
    const LIFE: u32 = PLAYER + 0x3A08;
    let (map, came) = (c.mem.r32(GAME), *CAME.lock().unwrap());
    crate::aim::plays() && a_place(map) && came.0 == map && c.mem.r32(GAME + SCRIPT) != 0 && c.mem.r32(GAME + EVENT) == 0 && c.mem.r32(LIFE) as i32 > 0 && c.mem.r8(TASK_WORKS) == 0
}

/// Der Block eines Platzes (1 bis 5) in der gelesenen Datei.
fn block(file: u32, slot: u32) -> u32 {
    file + 0x1000 + 0x3000 * (slot - 1)
}

/// Im Block: der Kopf mit der Etappe, dahinter die Spieldaten.
const HEAD_STAGE: u32 = 0x88;
const DATA: u32 = 0xC0;

fn slot() -> Option<u32> {
    Some(CHOSEN.load(Relaxed)).filter(|slot| (1..=SLOTS).contains(slot))
}

/// Einmal je Lesen der Fernbedienung, vom Faden des Spiels. Derselbe Ablauf wie 80059a3c: Datei lesen, Platz schreiben, fertig.
pub fn every_picture(c: &mut Cpu) {
    const READ: u32 = 0x8005_99EC;
    const WRITE: u32 = 0x8005_99F8;
    const FINISH: u32 = 0x8005_9A18;
    /// So lange darf es dauern.
    const LONGEST: u32 = 600;
    let now = saving();
    let state = c.mem.r32(STATE);
    // (Ist das Schreiben fertig, hat das Spiel sie schon weggelegt.)
    let file = c.mem.r32(FILE);
    let ours = file != 0 && file == BUFFER.load(Relaxed);
    let next = match now {
        // (Im Menü stand das Spiel: Die Kamera meldet sich erst mit den nächsten Bildern wieder.)
        Saving::Asked(pictures) if !plays(c) => {
            if pictures < 30 {
                Saving::Asked(pictures + 1)
            } else {
                Saving::NotNow
            }
        }
        Saving::Asked(_) => {
            let kept = FOLDER.lock().unwrap().as_deref().map(keep);
            if let Some(Err(e)) = kept {
                eprintln!("[komfort] nicht gespeichert, denn die Sicherung davor ging nicht: {e}");
                Saving::Failed
            } else {
                call(c, READ, &[]);
                BUFFER.store(c.mem.r32(FILE), Relaxed);
                Saving::Reading(0)
            }
        }
        Saving::Reading(_) if !ours => Saving::Failed,
        Saving::Writing(..) if !ours && file != 0 => Saving::Failed,
        Saving::Reading(pictures) => match state {
            // (Inzwischen kann eine Szene begonnen haben.)
            // Die Auswahl zeigte ihn leer, und das stimmt nicht: lieber nicht.
            READY if slot().is_some_and(|slot| c.mem.r32(block(file, slot) + HEAD_STAGE) != 0) && !OVERWRITE.load(Relaxed) => {
                call(c, FINISH, &[]);
                Saving::Failed
            }
            READY => match slot().filter(|_| plays_on(c)) {
                Some(slot) => {
                    let (map, entrance) = *CAME.lock().unwrap();
                    eprintln!("[komfort] speichert auf Platz {slot}: Karte {map:08x}, Eingang {entrance:x}, Etappe {}", c.mem.r32(GAME + STAGE));
                    with_place(c.mem, entrance, || call(c, WRITE, &[slot]));
                    Saving::Writing(0, slot)
                }
                None => {
                    call(c, FINISH, &[]);
                    Saving::NotNow
                }
            },
            WRONG => {
                call(c, FINISH, &[]);
                Saving::Failed
            }
            _ if pictures > LONGEST => Saving::Failed,
            _ => Saving::Reading(pictures + 1),
        },
        Saving::Writing(pictures, slot) => match state {
            READY => {
                call(c, FINISH, &[]);
                eprintln!("[komfort] gespeichert");
                Saving::Done(slot)
            }
            WRONG => {
                call(c, FINISH, &[]);
                Saving::Failed
            }
            _ if pictures > LONGEST => Saving::Failed,
            _ => Saving::Writing(pictures + 1, slot),
        },
        _ => return,
    };
    if matches!(next, Saving::NotNow | Saving::Failed) {
        eprintln!("[komfort] nicht gespeichert: {next:?}");
    }
    if !next.runs() {
        UNSEEN.store(true, Relaxed);
        *ENDED.lock().unwrap() = Some(Instant::now());
    }
    *SAVING.lock().unwrap() = next;
}

/// Wie `plays`, während die eigene Aufgabe arbeitet.
fn plays_on(c: &Cpu) -> bool {
    let map = c.mem.r32(GAME);
    crate::aim::plays() && a_place(map) && CAME.lock().unwrap().0 == map && c.mem.r32(GAME + EVENT) == 0
}

/// Während `write` die Spieldaten kopiert, stehen Zeichen, Eingang und Etappe darin.
fn with_place<T>(mem: Mem, entrance: u32, write: impl FnOnce() -> T) -> T {
    let fields = [MARK, ENTRANCE, STAGE_KEPT, STAGE].map(|field| GAME + field);
    let before = fields.map(|at| mem.r32(at));
    let stage = before[3];
    for (at, value) in fields.into_iter().zip([OURS, entrance, stage, stage.max(1)]) {
        mem.w32(at, value);
    }
    let done = write();
    for (at, value) in fields.into_iter().zip(before) {
        mem.w32(at, value);
    }
    done
}

/// Mit den Spielständen lädt das Spiel auch die Sprache, in der sie entstanden, und gleich danach seine Texte. Eine im Menü gewählte geht vor.
extern "C" fn hle_load_options(c: &mut Cpu) {
    let at = c.r[4] + 0x10;
    let Some(language) = crate::words::wanted() else { return original(0x8005_A4F8, c) };
    // (Die Texte lädt es noch in diesem Aufruf; die gelesene Datei bleibt danach, wie sie war.)
    let kept = c.mem.r32(at);
    c.mem.w32(at, language);
    original(0x8005_A4F8, c);
    c.mem.w32(at, kept);
}

/// Lädt die Spieldaten eines Platzes: Ein Stand von hier geht an seinem Eingang weiter, einer vom Lagerfeuer dort.
extern "C" fn hle_load_slot(c: &mut Cpu) {
    original(0x8005_a52c, c);
    let mem = c.mem;
    let resume = (mem.r32(GAME + MARK) == OURS).then(|| (mem.r32(GAME), mem.r32(GAME + ENTRANCE))).filter(|&(map, _)| a_place(map));
    if resume.is_some() {
        mem.w32(GAME + STAGE, mem.r32(GAME + STAGE_KEPT));
        for field in [MARK, ENTRANCE, STAGE_KEPT] {
            mem.w32(GAME + field, 0);
        }
    }
    *RESUME.lock().unwrap() = resume;
}

/// Jeder Weg in eine Karte: `(Verwalter, Karte, Eingang)`.
extern "C" fn hle_change_map(c: &mut Cpu) {
    /// Der Aufruf nach dem Laden, mit dem Ort der Etappe.
    const AFTER_LOADING: u32 = 0x8001_8780;
    if c.lr == AFTER_LOADING && let Some((map, entrance)) = RESUME.lock().unwrap().take() {
        eprintln!("[komfort] geht weiter in Karte {map:08x}, Eingang {entrance:x}");
        (c.r[4], c.r[5]) = (map, entrance);
    }
    *CAME.lock().unwrap() = (c.r[4], c.r[5]);
    original(0x8001_8d9c, c);
}

/// Sichert den Spielstand im Datenordner.
pub fn keep(data: &Path) -> std::io::Result<()> {
    keep_save(&data.join(SAVE), &data.join("sicherung"))
}

/// Kopiert den Spielstand bei jedem Start und vor jedem „Jetzt speichern“ nach `sicherung/`, wenn er sich geändert hat; die neuesten zehn bleiben. (Die Sicherung der Basis
/// greift nicht: Das Spiel verschiebt eine fertige Datei, statt die alte zu überschreiben.)
fn keep_save(save: &Path, folder: &Path) -> std::io::Result<()> {
    const KEPT: usize = 10;
    let Ok(now) = std::fs::read(save) else { return Ok(()) };
    std::fs::create_dir_all(folder)?;
    let mut kept: Vec<PathBuf> = std::fs::read_dir(folder)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "sav")).collect();
    kept.sort();
    if kept.last().is_some_and(|last| std::fs::read(last).is_ok_and(|old| old == now)) {
        return Ok(());
    }
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let (to, partial) = (folder.join(format!("Fragile-{seconds:012}.sav")), folder.join("neu"));
    std::fs::write(&partial, now)?;
    std::fs::rename(partial, &to)?;
    kept.push(to);
    for old in kept.iter().rev().skip(KEPT) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_save_is_kept_once_and_ten_at_most() {
        let folder = std::env::temp_dir().join(format!("fd-sav-{}", std::process::id()));
        let (save, kept) = (folder.join("Fragile.sav"), folder.join("sicherung"));
        let count = || std::fs::read_dir(&kept).map_or(0, |all| all.count());
        std::fs::create_dir_all(&kept).unwrap();
        keep_save(&save, &kept).unwrap();
        assert_eq!(count(), 0);
        for n in 0..12 {
            std::fs::write(kept.join(format!("Fragile-{n:012}.sav")), [n]).unwrap();
        }
        std::fs::write(&save, b"neu").unwrap();
        keep_save(&save, &kept).unwrap();
        keep_save(&save, &kept).unwrap();
        assert_eq!(count(), 10);
        assert!(!kept.join("Fragile-000000000002.sav").exists() && kept.join("Fragile-000000000003.sav").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_slots_tell_what_lies_there() {
        let mut file = vec![0; 0x10000];
        let mut put = |at: u32, value: u32| file[at as usize..at as usize + 4].copy_from_slice(&value.to_be_bytes());
        // Der Kopf eines echten Standes: 31.12.2026, Stufe 1, 13:09 Minuten.
        for (at, value) in [(0x80, 0x00B7_E4C2), (0x84, 0x8F48_8F41), (0x88, 1), (0x8C, 1), (0x98, 0xB903), (DATA + MARK, OURS)] {
            put(block(0, 5) + at, value);
        }
        put(block(0, 2) + HEAD_STAGE, 3);
        let slots: [Option<Kept>; 5] = std::array::from_fn(|i| kept(&file, i as u32 + 1));
        let five = slots[4].unwrap();
        assert_eq!((&five.when[..3], five.level, five.seconds, five.ours), (&[31, 12, 2026][..], 1, 789, true));
        assert!(slots[0].is_none() && !slots[1].unwrap().ours && likely(&slots) == 5);
        assert_eq!([date(0), date(59), date(60), date(366)], [[1, 1, 2000], [29, 2, 2000], [1, 3, 2000], [1, 1, 2001]]);
        assert_eq!(likely(&[None; 5]), 5);
        assert!(kept(&[], 1).is_none());
    }

    #[test]
    fn only_places_one_plays_in_count() {
        assert!(a_place(0x6000_5007) && a_place(0x6000_5058) && a_place(0x6000_50AC));
        assert!(!a_place(0x6000_505A) && !a_place(0x6000_505D) && !a_place(0x6000_506B) && !a_place(0));
    }
}
