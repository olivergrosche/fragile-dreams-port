//! Eingriffe ins Spiel. Zeiger und Kamera stehen in `aim.rs`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wii_runtime::{Cpu, GuestFn, Mem};

pub const HOOKS: [(&str, GuestFn); 1] = [("add_experience", hle_add_experience)];

/// So viele Erfahrungspunkte statt einem (Komfort-Menü).
pub static EXPERIENCE: AtomicU32 = AtomicU32::new(1);

/// Ruft eine Funktion des Spiels auf, gibt ihr Ergebnis zurück und lässt die Register, wie sie waren.
pub fn call(c: &mut Cpu, address: u32, arguments: &[u32]) -> u32 {
    let saved = c.save_registers();
    c.r[3..3 + arguments.len()].copy_from_slice(arguments);
    c.lr = 0;
    c.call_indirect(address);
    let result = c.r[3];
    c.restore_registers(&saved);
    result
}

/// `(Spieler, Punkte)`: Hier kommt alle Erfahrung an. Mehrere Stufen auf einmal, die Grenze bei Stufe 35 und bei 999.999 Punkten kennt das Spiel selbst.
extern "C" fn hle_add_experience(c: &mut Cpu) {
    c.r[4] = more(c.r[4], EXPERIENCE.load(Relaxed));
    crate::code::original(0x800d_af68, c);
}

fn more(points: u32, times: u32) -> u32 {
    if points as i32 <= 0 { points } else { points.saturating_mul(times).min(999_999.max(points)) }
}

/// Woher die Suchklänge kommen (Stimmen und Geräusche, die man nach Gehör sucht): 1 aus der Fernbedienung, 0 mit dem übrigen Ton.
/// Aus der Fernbedienung wären sie hier sehr leise, und einer, der außer Hörweite beginnt, bliebe bis zu 90 s stumm.
const FROM_THE_REMOTE: u32 = 0x8041_0fe8;
/// Die acht Suchklänge, die gerade zu hören sind, je 0x1c Bytes: +0x28 das Ding, +0x34 die Lautstärke nach Abstand und Blickrichtung, 0 bis 127.
const SOUGHT: u32 = 0x8030_1830;
/// Hört ein Klang auf, senkt das Spiel seine Lautstärke bis hierher und lässt sie dann stehen.
const OVER: u8 = 8;

/// Ob die Suchhilfe an ist (Komfort-Menü).
pub static SEARCH_HELP: AtomicBool = AtomicBool::new(false);
/// Wie viele Balken sie zeigt; `u32::MAX` keine.
static BARS: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn bars() -> Option<u32> {
    Some(BARS.load(Relaxed)).filter(|&bars| bars != u32::MAX && SEARCH_HELP.load(Relaxed))
}

/// Die Lautstärken schwanken, und Stimmen machen Pausen: Die Balken steigen sofort und fallen langsam.
struct Search {
    level: f32,
    heard: Option<Instant>,
}

impl Search {
    const FALL: f32 = 25.0;
    const STAYS: Duration = Duration::from_secs(12);

    fn next(&mut self, loudest: u8, dt: f32, now: Instant) -> Option<u32> {
        if loudest > OVER {
            self.heard = Some(now);
        }
        self.level = (self.level - Self::FALL * dt).max(f32::from(loudest)).max(0.0);
        self.heard.filter(|&heard| now - heard < Self::STAYS)?;
        Some([9.0, 20.0, 33.0, 48.0, 65.0].iter().filter(|&&least| self.level >= least).count() as u32)
    }
}

fn loudest(mem: Mem) -> u8 {
    (0..8).map(|i| SOUGHT + 0x1c * i).filter(|&at| mem.r16(at + 0x28) != 0).map(|at| mem.r8(at + 0x34)).max().unwrap_or(0)
}

/// Einmal je Lesen der Fernbedienung, vom Faden des Spiels.
pub fn every_picture(c: &mut Cpu) {
    static SEARCH: Mutex<(Search, Option<Instant>)> = Mutex::new((Search { level: 0.0, heard: None }, None));
    c.mem.w8(FROM_THE_REMOTE, 0);
    crate::save::every_picture(c);
    let now = Instant::now();
    let mut search = SEARCH.lock().unwrap();
    let dt = search.1.replace(now).map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
    BARS.store(search.0.next(loudest(c.mem), dt, now).unwrap_or(u32::MAX), Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_grows_but_never_past_what_the_game_can_hold() {
        assert_eq!((more(150, 1), more(150, 16), more(600_000, 2), more(0, 16)), (150, 2400, 999_999, 0));
        assert_eq!(more(-5_i32 as u32, 16) as i32, -5);
    }

    #[test]
    fn the_bars_rise_at_once_fall_slowly_and_go() {
        let (mut search, start) = (Search { level: 0.0, heard: None }, Instant::now());
        let after = |s: f32| start + Duration::from_secs_f32(s);
        assert_eq!(search.next(OVER, 0.03, start), None);
        assert_eq!(search.next(9, 0.03, start), Some(1));
        assert_eq!(search.next(70, 0.03, after(0.1)), Some(5));
        assert_eq!(search.next(0, 0.4, after(0.5)), Some(4));
        assert_eq!(search.next(0, 3.0, after(3.5)), Some(0));
        assert_eq!(search.next(0, 1.0, after(12.5)), None);
    }
}
