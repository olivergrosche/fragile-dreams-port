//! Zeiger und Kamera für jedes Gerät allein. Mit der Maus zeigt der Cursor, wie es die Fernbedienung tat, und am Bildrand
//! dreht das Spiel die Kamera selbst. Mit Pad und Fingern dreht der rechte Stick (oder das Wischen) die Kamera direkt, und
//! der Zeiger, dem die Lampe folgt, kehrt vor die Figur zurück. Leicht ausgelenkt zielt der rechte Stick nur mit dem Zeiger. Wo keine Kamera läuft (Menüs, Titel), bewegen beide Sticks den Zeiger.

use crate::code::original;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use wii_input::touch;
use wii_runtime::{Cpu, GuestFn};
use wii_settings::Device;

pub const HOOKS: [(&str, GuestFn); 3] = [("camera_behind", hle_camera_behind), ("camera_eyes", hle_camera_eyes), ("camera_place", hle_camera_place)];

/// In Prozent.
pub static CAMERA_SPEED: AtomicU32 = AtomicU32::new(100);
pub static CAMERA_INVERT: AtomicBool = AtomicBool::new(false);

/// Was der Spieler gerade sieht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Keine Kamera: Menü, Titel, Film.
    #[default]
    Menu,
    /// Die Kamera folgt der Figur.
    Behind,
    /// Der Blick aus ihren Augen, solange B gehalten wird.
    Eyes,
}

/// Bogenmaß je Sekunde bei vollem Stick.
const TURN: f32 = 2.4;
/// So schnell hebt und senkt er die Lampe und bewegt er in Menüs den Zeiger, in halben Bildern je Sekunde.
const LIFT: f32 = 1.5;
const CURSOR: f32 = 1.9;
/// So weit läuft die Lampe der Drehung voraus. (Ab 0,5 drehte das Spiel die Kamera zusätzlich.)
const LEAN: f32 = 0.4;
/// So hoch und tief geht sie.
const HIGHEST: f32 = 0.85;
/// So lange zeigt sie dorthin, wo ein Finger getippt hat, bevor sie zur Mitte zurückkehrt.
const TAPPED: f32 = 1.0;
const DEAD_ZONE: f32 = 0.18;

/// Der Zeiger von Pad und Fingern: x nach rechts, y nach unten, je -1 bis 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Aim {
    at: [f32; 2],
    view: View,
    /// Sekunden, die er noch auf der angetippten Stelle bleibt.
    stays: f32,
    /// Sekunden, die schon ein Menü zu sehen ist.
    away: f32,
    /// Zuletzt wurde kräftig gedreht: Lässt man los, kehrt der Zeiger zur Mitte zurück. Nach feinem Zielen bleibt er stehen.
    turned: bool,
}

/// Kleine Ausschläge fein, große schnell.
fn soft([x, y]: [f32; 2]) -> [f32; 2] {
    let far = x.hypot(y);
    if far <= DEAD_ZONE {
        return [0.0; 2];
    }
    let push = ((far - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0).powf(1.6);
    [x / far * push, y / far * push]
}

impl Aim {
    /// Ein Bild weiter, `dt` Sekunden, mit beiden Sticks (y nach oben). Zurück kommt, wie weit sich die Kamera nach rechts und oben dreht.
    fn pad(&mut self, view: View, walk: [f32; 2], look: [f32; 2], dt: f32) -> [f32; 2] {
        self.enter(view, dt);
        let [x, y] = soft(look);
        match view {
            View::Menu => {
                let walk = soft(walk);
                self.at[0] += (x + walk[0]).clamp(-1.0, 1.0) * CURSOR * dt;
                self.at[1] -= (y + walk[1]).clamp(-1.0, 1.0) * CURSOR * 16.0 / 9.0 * dt;
                self.at = self.at.map(|v| v.clamp(-0.98, 0.98));
                [0.0; 2]
            }
            View::Behind => {
                let turn = self.aim(0, look[0], TURN, dt);
                self.at[1] = (self.at[1] - y * LIFT * dt).clamp(-HIGHEST, HIGHEST);
                [turn, 0.0]
            }
            View::Eyes => [self.aim(0, look[0], TURN * 0.7, dt), -self.aim(1, -look[1], TURN * 0.6, dt)],
        }
    }

    /// Eine Achse des rechten Sticks (0 nach rechts, 1 nach unten): Leicht ausgelenkt bewegt er den Zeiger, und der bleibt stehen; am
    /// Rand seines Feldes und bei vollem Ausschlag dreht sich die Kamera. Zurück kommt, wie weit.
    fn aim(&mut self, axis: usize, stick: f32, speed: f32, dt: f32) -> f32 {
        const FINE: f32 = 0.9;
        let push = ((stick.abs() - DEAD_ZONE) / (1.0 - DEAD_ZONE)).clamp(0.0, 1.0);
        let strong = ((push - 0.6) / 0.3).clamp(0.0, 1.0);
        let push = push.copysign(stick);
        if strong > 0.5 {
            self.turned = true;
        } else if push != 0.0 {
            self.turned = false;
        }
        if strong > 0.5 || push == 0.0 && self.turned {
            let to = if push == 0.0 { 0.0 } else { LEAN.max(self.at[axis] * push.signum()).copysign(push) };
            self.at[axis] += (to - self.at[axis]) * (1.0 - (-8.0 * dt).exp());
        }
        let wanted = self.at[axis] + push * (1.0 - strong) * FINE * dt;
        // (Ein Zeiger, der schon weiter außen steht, bleibt dort: an der Grenze des Blicks.)
        let edge = LEAN.max(self.at[axis].abs());
        self.at[axis] = wanted.clamp(-edge, edge);
        (wanted - self.at[axis]) * 1.2 + push * strong * speed * dt
    }

    /// Der Blick kam um so viel nicht weiter nach oben, wie er sollte: Dann geht der Zeiger weiter.
    fn stopped(&mut self, up: f32) {
        self.at[1] = (self.at[1] - up * 1.2).clamp(-HIGHEST, HIGHEST);
        self.turned = false;
    }

    /// Dasselbe mit Fingern: `look` ist schon ein Winkel (y nach oben), `tapped` die Stelle eines Tippens, das das Spiel noch nicht kennt.
    fn finger(&mut self, view: View, look: [f32; 2], tapped: Option<[f32; 2]>, dt: f32) -> [f32; 2] {
        self.enter(view, dt);
        if let Some(at) = tapped {
            (self.at, self.stays) = (at, TAPPED);
        }
        if look != [0.0; 2] {
            self.stays = 0.0;
        }
        self.stays = (self.stays - dt).max(0.0);
        if self.stays > 0.0 {
            return look;
        }
        match view {
            View::Menu => [0.0; 2],
            View::Behind => {
                self.at[1] = (self.at[1] - look[1] * 1.3).clamp(-HIGHEST, HIGHEST);
                self.drift([0.0, self.at[1]], dt);
                [look[0], 0.0]
            }
            View::Eyes => {
                self.drift([0.0; 2], dt);
                look
            }
        }
    }

    /// (Stockt das Spiel kurz, sieht das wie ein Menü aus: Die Lampe bleibt dann, wo sie war.)
    fn enter(&mut self, view: View, dt: f32) {
        if view == View::Menu {
            self.away += dt;
        } else if std::mem::take(&mut self.away) > 0.4 {
            self.at = [0.0; 2];
        }
        self.view = view;
    }

    fn drift(&mut self, to: [f32; 2], dt: f32) {
        let part = 1.0 - (-8.0 * dt).exp();
        for (at, to) in self.at.iter_mut().zip(to) {
            *at += (to - *at) * part;
        }
    }
}

struct State {
    aim: Aim,
    /// Wann das Spiel zuletzt welche Kamera bewegt hat.
    seen: Option<(View, Instant)>,
    /// Wie weit sie sich beim nächsten Mal drehen soll, nach rechts und oben.
    turn: [f32; 2],
    /// Wo die Maus zuletzt über dem Bild war.
    mouse: Option<[f32; 2]>,
    /// Wo er war, als das Steuerkreuz ihn in einem Menü ausblendete.
    hidden: Option<[f32; 2]>,
    last: Option<Instant>,
}
static STATE: Mutex<State> = Mutex::new(State { aim: Aim { at: [0.0; 2], view: View::Menu, stays: 0.0, away: 0.0, turned: false }, seen: None, turn: [0.0; 2], mouse: None, hidden: None, last: None });

/// Die Kamera ruht so lange, bevor es ein Menü ist.
const STILL: Duration = Duration::from_millis(250);

/// Der Zeiger für das Spiel, einmal je Lesen der Fernbedienung; `by_mouse` ist der der Maus.
pub fn pointer(by_mouse: Option<[f32; 2]>, buttons: u32) -> Option<[f32; 2]> {
    let at = point(by_mouse);
    let mut state = STATE.lock().unwrap();
    let menu = state.aim.view == View::Menu;
    hide_for_the_cross(&mut state.hidden, menu, buttons, at)
}

/// In Menüs wählt das Steuerkreuz nur, solange der Zeiger auf keinem Eintrag steht. Wer es benutzt, sieht deshalb keinen Zeiger, bis er ihn wieder bewegt.
fn hide_for_the_cross(hidden: &mut Option<[f32; 2]>, menu: bool, buttons: u32, at: Option<[f32; 2]>) -> Option<[f32; 2]> {
    use wii_input::button::{DOWN, LEFT, RIGHT, UP};
    let at = at?;
    if !menu {
        *hidden = None;
    } else if buttons & (UP | DOWN | LEFT | RIGHT) != 0 {
        *hidden = Some(at);
    } else if hidden.is_some_and(|was| (was[0] - at[0]).hypot(was[1] - at[1]) > 0.01) {
        *hidden = None;
    }
    hidden.is_none().then_some(at)
}

fn point(by_mouse: Option<[f32; 2]>) -> Option<[f32; 2]> {
    let device = wii_input::device();
    let pad = if matches!(device, Device::Gamepad(_)) { wii_input::pad() } else { None };
    let fingers = pad.is_none() && wii_input::touch_controls_shown();
    let place = wii_input::cursor_place();
    let tapped = place.filter(|_| wii_input::finger_taps());
    let mut state = STATE.lock().unwrap();
    let now = Instant::now();
    let dt = state.last.replace(now).map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
    let view = state.seen.filter(|(_, at)| at.elapsed() < STILL).map_or(View::Menu, |(view, _)| view);
    if view != state.aim.view {
        eprintln!("[steuerung] {view:?}");
    }
    wii_input::set_menu_pick(view == View::Menu);
    touch::set_stands(view == View::Eyes);
    let speed = CAMERA_SPEED.load(Relaxed) as f32 / 100.0;
    let up = if CAMERA_INVERT.load(Relaxed) { -1.0 } else { 1.0 };
    let turn = if let Some(pad) = pad {
        let [x, y] = pad.stick(false);
        let turn = state.aim.pad(view, pad.stick(true), [x, if view == View::Menu { y } else { y * up }], dt);
        turn.map(|v| v * speed)
    } else if fingers {
        let [x, y] = if view == View::Menu { [0.0; 2] } else { touch::take_look() };
        let turn = state.aim.finger(view, [x * speed, y * up * speed], tapped, dt);
        if view == View::Menu {
            return place.map(|at| at.map(|v| v.clamp(-1.0, 1.0)));
        }
        turn
    } else {
        state.aim.enter(view, dt);
        // Neben dem Bild bleibt der Zeiger am Rand, sonst hörte die Kamera dort auf, sich zu drehen.
        state.mouse = by_mouse.or(place.map(|at| at.map(|v| v.clamp(-1.0, 1.0)))).or(state.mouse);
        return state.mouse;
    };
    state.turn = [state.turn[0] + turn[0], state.turn[1] + turn[1]];
    Some(state.aim.at)
}

/// Ob gerade eine Kamera läuft: Dann wird gespielt.
pub fn plays() -> bool {
    STATE.lock().unwrap().seen.is_some_and(|(_, at)| at.elapsed() < STILL)
}

/// Das Spiel bewegt diese Kamera; zurück kommt, wie weit sie sich drehen soll.
fn moves(view: View) -> [f32; 2] {
    let mut state = STATE.lock().unwrap();
    state.seen = Some((view, Instant::now()));
    std::mem::take(&mut state.turn)
}

/// Neigung und Drehung im Kameraobjekt, im Bogenmaß: nach oben und nach links wachsend.
const PITCH: u32 = 0x10;
const YAW: u32 = 0x14;

/// Die Kamera hinter der Figur: (Kamera, Kameraobjekt, Ziel oder 0).
extern "C" fn hle_camera_behind(c: &mut Cpu) {
    let turn = moves(View::Behind);
    STATE.lock().unwrap().turn = turn;
    original(0x8000_b20c, c);
    STATE.lock().unwrap().turn = [0.0; 2];
}

/// Setzt sie auf ihren Platz, nachdem das Spiel sie nach dem Zeiger gedreht hat.
extern "C" fn hle_camera_place(c: &mut Cpu) {
    const FOLLOWS: u32 = 0x8000_b9a4;
    if c.lr == FOLLOWS {
        let [right, _] = std::mem::take(&mut STATE.lock().unwrap().turn);
        let yaw = c.r[4] + YAW;
        c.mem.wf32(yaw, c.mem.rf32(yaw) - right);
    }
    original(0x8000_c000, c);
}

/// Der Blick aus den Augen: Die Grenzen nach oben und unten setzt das Spiel danach.
extern "C" fn hle_camera_eyes(c: &mut Cpu) {
    const OBJECT: u32 = 0x18;
    /// Noch auf dem Weg in den Blick oder zurück.
    const MOVING: u32 = 0xFE8;
    let camera = c.r[3];
    let [right, up] = moves(View::Eyes);
    if c.mem.r32(camera + MOVING) & 3 == 0 {
        let (pitch, yaw) = (camera + OBJECT + PITCH, camera + OBJECT + YAW);
        c.mem.wf32(pitch, c.mem.rf32(pitch) + up);
        c.mem.wf32(yaw, c.mem.rf32(yaw) - right);
        let wanted = c.mem.rf32(pitch);
        original(0x8000_a940, c);
        let missing = wanted - c.mem.rf32(pitch);
        if up != 0.0 && missing * up > 0.0 {
            STATE.lock().unwrap().aim.stopped(missing);
        }
        return;
    }
    original(0x8000_a940, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    #[test]
    fn the_right_stick_turns_the_camera_and_the_lamp_returns_in_front() {
        let mut aim = Aim::default();
        let turned: f32 = (0..30).map(|_| aim.pad(View::Behind, [0.0; 2], [1.0, 0.0], DT)[0]).sum();
        assert!((turned - TURN).abs() < 0.01);
        // Voraus, aber nie so weit, dass das Spiel die Kamera selbst dreht.
        assert!(aim.at[0] > 0.3 && aim.at[0] < 0.5);
        for _ in 0..60 {
            assert_eq!(aim.pad(View::Behind, [1.0, 1.0], [0.1, 0.0], DT), [0.0; 2]);
        }
        assert!(aim.at[0].abs() < 0.01);
        // Hoch und runter bleibt sie, wo sie ist.
        for _ in 0..10 {
            aim.pad(View::Behind, [0.0; 2], [0.0, 1.0], DT);
        }
        let high = aim.at[1];
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], DT);
        assert!(high < -0.3 && aim.at[1] == high);
        // Auch wenn das Spiel kurz stockt, aber nicht nach einem Menü.
        aim.pad(View::Menu, [0.0; 2], [0.0; 2], 0.1);
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], DT);
        assert_eq!(aim.at[1], high);
        for _ in 0..30 {
            aim.pad(View::Menu, [0.0; 2], [0.0; 2], DT);
        }
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], DT);
        assert_eq!(aim.at[1], 0.0);
    }

    #[test]
    fn both_sticks_move_the_cursor_in_menus_as_far_as_the_edge() {
        for (walk, look) in [([1.0, 0.0], [0.0; 2]), ([0.0; 2], [1.0, 0.0])] {
            let mut aim = Aim::default();
            for _ in 0..60 {
                assert_eq!(aim.pad(View::Menu, walk, look, DT), [0.0; 2]);
            }
            assert_eq!(aim.at, [0.98, 0.0]);
        }
    }

    #[test]
    fn the_cross_hides_the_pointer_in_menus_until_it_is_moved() {
        use wii_input::button::{A, DOWN};
        let (mut hidden, here) = (None, Some([0.1, 0.2]));
        assert_eq!(hide_for_the_cross(&mut hidden, true, A, here), here);
        assert_eq!(hide_for_the_cross(&mut hidden, true, DOWN, here), None);
        assert_eq!(hide_for_the_cross(&mut hidden, true, A, here), None);
        assert_eq!(hide_for_the_cross(&mut hidden, true, 0, Some([0.3, 0.2])), Some([0.3, 0.2]));
        // Im Spiel öffnet es nur die Menüs.
        assert_eq!(hide_for_the_cross(&mut hidden, false, DOWN, here), here);
    }

    #[test]
    fn a_light_push_aims_and_the_pointer_stays_there() {
        for view in [View::Behind, View::Eyes] {
            let mut aim = Aim::default();
            for _ in 0..10 {
                assert_eq!(aim.pad(view, [0.0; 2], [0.5, 0.0], DT)[0], 0.0);
            }
            let there = aim.at[0];
            assert!(there > 0.05 && there < LEAN);
            for _ in 0..60 {
                aim.pad(view, [0.0; 2], [0.0; 2], DT);
            }
            assert_eq!(aim.at[0], there);
            // Am Rand seines Feldes nimmt er die Kamera mit.
            let turned: f32 = (0..90).map(|_| aim.pad(view, [0.0; 2], [0.5, 0.0], DT)[0]).sum();
            assert!(turned > 0.2 && aim.at[0] <= LEAN, "{turned} {:?}", aim.at);
        }
        // Wo der Blick nicht weiter hinunter kann, geht der Zeiger hinunter, und mit dem Stick wieder hinauf.
        let mut aim = Aim::default();
        aim.pad(View::Eyes, [0.0; 2], [0.0, -1.0], DT);
        for _ in 0..30 {
            let [_, up] = aim.pad(View::Eyes, [0.0; 2], [0.0, -1.0], DT);
            aim.stopped(up);
        }
        assert!(aim.at[1] > 0.7, "{:?}", aim.at);
        let low = aim.at[1];
        aim.pad(View::Eyes, [0.0; 2], [0.0; 2], DT);
        assert_eq!(aim.at[1], low);
        aim.pad(View::Eyes, [0.0; 2], [0.0, 0.5], DT);
        assert!(aim.at[1] < low);
    }

    #[test]
    fn in_the_eyes_the_stick_turns_both_ways_and_a_tap_points() {
        let mut aim = Aim::default();
        let [right, up] = aim.pad(View::Eyes, [0.0; 2], [0.9, 0.9], DT);
        assert!(right > 0.0 && up > 0.0);
        aim.finger(View::Eyes, [0.0; 2], Some([0.6, -0.2]), DT);
        assert_eq!(aim.at, [0.6, -0.2]);
        for _ in 0..90 {
            aim.finger(View::Eyes, [0.0; 2], None, DT);
        }
        assert!(aim.at[0].abs() < 0.02);
        // Wischen beendet das Zeigen sofort.
        aim.finger(View::Behind, [0.0; 2], Some([0.6, 0.0]), DT);
        assert_eq!(aim.finger(View::Behind, [0.1, 0.0], None, DT), [0.1, 0.0]);
        assert!(aim.at[0] < 0.6);
    }
}
