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

pub const HOOKS: [(&str, GuestFn); 7] = [
    ("camera_behind", hle_camera_behind),
    ("camera_eyes", hle_camera_eyes),
    ("camera_place", hle_camera_place),
    ("turns_round", hle_turns_round),
    ("lamp", hle_lamp),
    ("beam", hle_beam),
    ("eyes_on", hle_eyes_on),
];

/// Seto dreht sich in jede Richtung um und läuft dorthin, statt rückwärts zu gehen.
pub static FREE_WALK: AtomicBool = AtomicBool::new(false);
/// Der rechte Stick und die Maus drehen die Kamera sofort, die Lampe bleibt in der Mitte, und Seto dreht sich mit.
pub static SHOOTER: AtomicBool = AtomicBool::new(false);

/// Ein Testlauf neben dem Bildschirm lässt die Maus in Ruhe.
pub static LEAVE_THE_MOUSE: AtomicBool = AtomicBool::new(false);

/// In Prozent.
pub static CAMERA_SPEED: AtomicU32 = AtomicU32::new(100);
pub static CAMERA_INVERT: AtomicBool = AtomicBool::new(false);
/// Wie weit die Kamera hinter ihm steht, in Prozent des Gewohnten.
pub static CAMERA_DISTANCE: AtomicU32 = AtomicU32::new(100);

fn distance() -> f32 {
    CAMERA_DISTANCE.load(Relaxed) as f32 / 100.0
}

/// Zielen durch Bewegen: 0 aus, 1 nur im Blick aus den Augen, 2 immer.
pub static GYRO: AtomicU32 = AtomicU32::new(0);
/// In Prozent: Bei 100 dreht sich die Kamera so weit wie der Controller.
pub static GYRO_SPEED: AtomicU32 = AtomicU32::new(100);

/// Der Stick des Nunchuks für das Spiel: Erst ab 99 % rennt Seto, und so weit kommen ausgeleierte und manche neue Sticks nicht mehr.
pub fn full_push([x, y]: [f32; 2]) -> [f32; 2] {
    const ENOUGH: f32 = 0.8;
    let far = x.hypot(y);
    let by = if far > ENOUGH { 1.0 / far } else { 1.0 / ENOUGH };
    [x * by, y * by]
}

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
    /// Wie im Shooter: Der Blick stand am Anschlag, und der Zeiger ging allein weiter, etwa zu Setos Füßen.
    beyond: bool,
    /// In welcher Ansicht zuletzt gespielt wurde.
    played: View,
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
    fn pad(&mut self, view: View, walk: [f32; 2], look: [f32; 2], shooter: bool, dt: f32) -> [f32; 2] {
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
            View::Behind if shooter => self.look([x * TURN * 1.15 * dt, y * TURN * 0.6 * dt], dt),
            View::Eyes if shooter => self.look([x * TURN * 0.8 * dt, y * TURN * 0.6 * dt], dt),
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

    /// Der Controller (oder das Tablet) wurde gedreht, `by` nach rechts und unten in halben Bildern. Wie im Shooter dreht das die Kamera, sonst
    /// zeigt er wie die Fernbedienung selbst, und am Rand dreht das Spiel. Zurück kommt, wie weit sich die Kamera dreht.
    fn gyro(&mut self, view: View, by: [f32; 2], shooter: bool, pad: bool) -> [f32; 2] {
        if view == View::Menu {
            self.at = [0, 1].map(|axis| (self.at[axis] + by[axis]).clamp(-0.98, 0.98));
            return [0.0; 2];
        }
        if shooter {
            let half = wii_input::TURN_ACROSS / 2.0;
            // `by` ist ein Weg im breiten Bild, also hoch und runter 16/9 des Winkels. Zur Seite muss man sich ganz umdrehen können:
            // mit dem Controller bei einer Drittel-Drehung der Hände. Das Tablet trägt das Bild selbst, da wäre das zu schnell.
            let across = if pad { 3.0 } else { 16.0 / 9.0 };
            return self.look([by[0] * half * across, -by[1] * half], 0.0);
        }
        self.at = [0, 1].map(|axis| {
            let edge = HIGHEST.max(self.at[axis].abs());
            (self.at[axis] + by[axis]).clamp(-edge, edge)
        });
        self.turned = false;
        [0.0; 2]
    }

    /// Der Blick kam um so viel nicht weiter nach oben, wie er sollte: Dann geht der Zeiger weiter.
    fn stopped(&mut self, up: f32) {
        self.at[1] = (self.at[1] - up * 1.2).clamp(-HIGHEST, HIGHEST);
        self.turned = false;
        self.beyond = true;
    }

    /// Wie im Shooter: `by` (nach rechts und oben) dreht den Blick, und der Zeiger bleibt in der Mitte. Ging er am
    /// Anschlag weiter, kommt er erst zurück, bevor der Blick sich wieder hebt oder senkt.
    fn look(&mut self, by: [f32; 2], dt: f32) -> [f32; 2] {
        let back = (-12.0 * dt).exp();
        self.at[0] *= back;
        if !self.beyond {
            self.at[1] *= back;
        } else if by[1] * self.at[1] > 0.0 {
            let left = self.at[1].abs() - by[1].abs() * 1.2;
            self.beyond = left > 0.0;
            self.at[1] = left.max(0.0).copysign(self.at[1]);
            return [by[0], 0.0];
        }
        by
    }

    /// Dasselbe mit Fingern: `look` ist schon ein Winkel (y nach oben), `tapped` die Stelle eines Tippens, das das Spiel noch nicht kennt.
    fn finger(&mut self, view: View, look: [f32; 2], tapped: Option<[f32; 2]>, shooter: bool, dt: f32) -> [f32; 2] {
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
            _ if shooter => self.look(look, dt),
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
        if view != View::Menu && std::mem::replace(&mut self.played, view) != view {
            self.beyond = false;
        }
        self.view = view;
    }

    /// Linker Stick gedrückt: Der Zeiger steht wieder in der Mitte, so wie man den Controller jetzt hält.
    fn home(&mut self) {
        (self.at, self.turned, self.beyond, self.stays) = ([0.0; 2], false, false, 0.0);
    }

    fn drift(&mut self, to: [f32; 2], dt: f32) {
        let part = 1.0 - (-8.0 * dt).exp();
        for (at, to) in self.at.iter_mut().zip(to) {
            *at += (to - *at) * part;
        }
    }
}

/// „Kamera hinter Seto“ beim Zielen wie im Shooter.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Centre {
    No,
    Asked,
    /// In diese Drehung, seit wann.
    To(f32, Instant),
}

struct State {
    aim: Aim,
    /// Wann das Spiel zuletzt welche Kamera bewegt hat.
    seen: Option<(View, Instant)>,
    /// Der linke Stick ist gedrückt.
    clicked: bool,
    /// Wie weit sie sich beim nächsten Mal drehen soll, nach rechts und oben.
    turn: [f32; 2],
    /// Wo die Maus zuletzt über dem Bild war.
    mouse: Option<[f32; 2]>,
    /// Wo er war, als das Steuerkreuz ihn in einem Menü ausblendete.
    hidden: Option<[f32; 2]>,
    last: Option<Instant>,
    /// Ob gerade gelaufen und wann zuletzt gezielt oder angegriffen wurde.
    walks: bool,
    aimed: Option<Instant>,
    struck: Option<Instant>,
    /// Wie weit die Lampe von dem Punkt weg in Laufrichtung zeigt: 0 bis 1.
    away: f32,
    /// Wohin sie dann leuchtet, und seit wann das gilt.
    lights: Option<([f32; 3], Instant)>,
    /// Der Punkt des Spiels, den der Schein an den Wänden dann ersetzt: Nach ihm dreht es am Bildrand die Kamera.
    shine: Option<[f32; 3]>,
    /// Z ist gedrückt, und die Kamera schwenkt noch hinter ihn: in welche Drehung.
    z: bool,
    centre: Centre,
    /// Wie weit die Kamera gerade rechts neben ihm steht, in Metern.
    shoulder: f32,
    /// Wie weit sie gerade gekippt ist (im Bogenmaß, nach oben wachsend).
    tilt: f32,
    /// Wie weit hinter ihm sie steht; 0 heißt, es gilt, was das Spiel sagt.
    reach: f32,
    /// Wo der Zeiger beim letzten Lesen war.
    pointed: [f32; 2],
    /// Die Maus wird in der Mitte gehalten und dreht die Kamera.
    held: bool,
    /// Was ein Testlauf statt ihrer bewegt, in Punkten nach rechts und unten.
    pushed: [f32; 2],
}
impl State {
    fn view(&self) -> View {
        self.seen.filter(|(_, at)| at.elapsed() < STILL).map_or(View::Menu, |(view, _)| view)
    }
}
static STATE: Mutex<State> = Mutex::new(State { aim: Aim { at: [0.0; 2], view: View::Menu, stays: 0.0, away: 0.0, turned: false, beyond: false, played: View::Menu }, seen: None, clicked: false, turn: [0.0; 2], mouse: None, hidden: None, last: None, walks: false, aimed: None, struck: None, away: 0.0, shoulder: 0.0, tilt: 0.0, reach: 0.0, lights: None, shine: None, z: false, centre: Centre::No, pointed: [0.0; 2], held: false, pushed: [0.0; 2] });

/// Die Kamera ruht so lange, bevor es ein Menü ist.
const STILL: Duration = Duration::from_millis(250);

/// Der Zeiger für das Spiel, einmal je Lesen der Fernbedienung; `by_mouse` ist der der Maus, `walk` der Stick des Nunchuks.
pub fn pointer(by_mouse: Option<[f32; 2]>, buttons: u32, walk: [f32; 2]) -> Option<[f32; 2]> {
    let at = point(by_mouse);
    let mut state = STATE.lock().unwrap();
    state.walks = walk[0].hypot(walk[1]) > 0.2;
    // Wer losläuft, zielt nicht mehr: Sonst drehte er sich nach dem Anhalten noch einmal um.
    if state.walks && state.aimed.is_some_and(|at| at.elapsed() > Duration::from_millis(100)) {
        state.aimed = None;
    }
    if buttons & wii_input::button::A != 0 {
        state.struck = Some(Instant::now());
    }
    if let Some(at) = at {
        if (at[0] - state.pointed[0]).hypot(at[1] - state.pointed[1]) > 0.004 {
            state.aimed = Some(Instant::now());
        }
        state.pointed = at;
    }
    let menu = state.aim.view == View::Menu;
    hide_for_the_cross(&mut state.hidden, menu, buttons, at)
}

/// Beim Zielen wie im Shooter schwenkt unsere Kamera auf Z selbst hinter ihn: Das Spiel blendete in seine eigene über, ohne Schulter und
/// Neigung, und sie hüpfte nur. Zurück kommen die Tasten für das Spiel.
pub fn centre(buttons: u32) -> u32 {
    use wii_input::button::Z;
    let mut state = STATE.lock().unwrap();
    let held = buttons & Z != 0;
    let was = std::mem::replace(&mut state.z, held);
    let pressed = held && !was;
    if !SHOOTER.load(Relaxed) || state.view() != View::Behind {
        return buttons;
    }
    if pressed {
        state.centre = Centre::Asked;
        // Er bleibt dabei stehen, wie er steht.
        state.aimed = None;
    }
    buttons & !Z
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
    // Eine echte Wii-Fernbedienung zeigt selbst, wohin.
    if wii_input::a_real_remote_leads() {
        let mut state = STATE.lock().unwrap();
        let dt = state.last.replace(Instant::now()).map_or(0.0, |last| last.elapsed().as_secs_f32().min(0.1));
        let view = state.view();
        state.aim.enter(view, dt);
        state.mouse = None;
        state.held = false;
        let_the_mouse_go();
        wii_input::take_turn();
        if view != View::Menu && by_mouse.is_some_and(|at| at[0].abs() > EDGE) {
            state.aimed = state.last;
        }
        return by_mouse;
    }
    let device = wii_input::device();
    let pad = if matches!(device, Device::Gamepad(_)) { wii_input::pad() } else { None };
    let fingers = pad.is_none() && wii_input::touch_controls_shown();
    let place = wii_input::cursor_place();
    let tapped = place.filter(|_| wii_input::finger_taps());
    let mut state = STATE.lock().unwrap();
    let now = Instant::now();
    let dt = state.last.replace(now).map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
    let view = state.view();
    if view != state.aim.view {
        eprintln!("[steuerung] {view:?}");
    }
    wii_input::set_menu_pick(view == View::Menu);
    // (Mit „Freies Laufen“ geht er auch in diesem Blick, also läuft man dort mit der linken Hälfte.)
    touch::set_stands(view == View::Eyes && !FREE_WALK.load(Relaxed));
    let speed = CAMERA_SPEED.load(Relaxed) as f32 / 100.0;
    let up = if CAMERA_INVERT.load(Relaxed) { -1.0 } else { 1.0 };
    let (by, moved) = wii_input::take_turn();
    let feels = match GYRO.load(Relaxed) {
        0 => false,
        1 => view == View::Eyes,
        // In Menüs nur mit dem Controller (am Tablet tippt man), und wer mit dem Steuerkreuz wählt, dem verschiebt ein Wackeln nichts.
        _ => view != View::Menu || pad.is_some() && (state.hidden.is_none() || moved),
    } && (pad.is_some() || fingers);
    let clicked = pad.as_ref().is_some_and(|pad| pad.button(wii_settings::PadButton::LeftThumb));
    let home = clicked && !std::mem::replace(&mut state.clicked, clicked) && GYRO.load(Relaxed) != 0;
    state.clicked = clicked;
    let by_look = pad.is_none() && !fingers && view != View::Menu && SHOOTER.load(Relaxed);
    if !by_look {
        state.held = false;
        let_the_mouse_go();
    }
    let turn = if let Some(pad) = pad {
        let [x, y] = pad.stick(false);
        if x.hypot(y) > DEAD_ZONE {
            state.aimed = Some(now);
        }
        let turn = state.aim.pad(view, pad.stick(true), [x, if view == View::Menu { y } else { y * up }], SHOOTER.load(Relaxed), dt);
        turn.map(|v| v * speed)
    } else if fingers {
        let [x, y] = if view == View::Menu { [0.0; 2] } else { touch::take_look() };
        if x != 0.0 || y != 0.0 {
            state.aimed = Some(now);
        }
        let turn = state.aim.finger(view, [x * speed, y * up * speed], tapped, SHOOTER.load(Relaxed), dt);
        if view == View::Menu {
            return place.map(|at| at.map(|v| v.clamp(-1.0, 1.0)));
        }
        turn
    } else if by_look {
        /// Im Bogenmaß je Punkt.
        const FINE: f32 = 0.0022;
        let first = !std::mem::replace(&mut state.held, true);
        let [x, y] = std::mem::take(&mut state.pushed);
        let by = hold_the_mouse(first);
        // (Kommt das Fenster wieder nach vorn, zählt der Weg dazwischen nicht.)
        state.held = by.is_some();
        let [right, down] = by.map_or([x, y], |by| [by[0] + x, by[1] + y]);
        if right != 0.0 || down != 0.0 {
            state.aimed = Some(now);
        }
        // Der Zeiger folgt der Kamera; in einem Menü beginnt er dort, wo die Maus steht.
        state.mouse = Some([0.0; 2]);
        let by = [right * FINE * speed, -down * FINE * up * speed];
        state.aim.finger(view, by, None, true, dt)
    } else {
        state.aim.enter(view, dt);
        // Neben dem Bild bleibt der Zeiger am Rand, sonst hörte die Kamera dort auf, sich zu drehen.
        // (Nicht `by_mouse`: Solange eine Wii-Fernbedienung gesucht wird, kann das der Zeiger der Basis für den rechten Stick sein.)
        state.mouse = place.map(|at| at.map(|v| v.clamp(-1.0, 1.0))).or(state.mouse);
        // Am Rand dreht das Spiel die Kamera weiter, auch wenn die Maus ruht: Seto dreht sich mit.
        if view != View::Menu && state.mouse.is_some_and(|at| at[0].abs() > EDGE) {
            state.aimed = Some(now);
        }
        return state.mouse;
    };
    state.turn = [state.turn[0] + turn[0], state.turn[1] + turn[1]];
    if feels {
        let fast = GYRO_SPEED.load(Relaxed) as f32 / 100.0;
        let turn = state.aim.gyro(view, by.map(|v| v * fast), SHOOTER.load(Relaxed), pad.is_some());
        state.turn = [state.turn[0] + turn[0], state.turn[1] + turn[1]];
        if moved {
            state.aimed = Some(now);
        }
    }
    if home {
        state.aim.home();
    }
    Some(state.aim.at)
}

/// Ab hier dreht das Spiel die Kamera nach dem Zeiger.
const EDGE: f32 = 0.5;

/// Das Komfort-Menü ist offen: Dort braucht man die Maus.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub fn menu_opens(open: bool) {
    MENU_OPEN.store(open, Relaxed);
    if open {
        let_the_mouse_go();
    }
}

/// Sie kann nicht aus dem Fenster.
static FENCED: AtomicBool = AtomicBool::new(false);

fn let_the_mouse_go() {
    if FENCED.swap(false, Relaxed) {
        #[cfg(windows)]
        // SAFETY: Ohne Rechteck ist die Maus wieder frei.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ClipCursor(std::ptr::null());
        }
    }
}

/// Ein Testlauf bewegt die Maus um so viele Punkte.
pub fn push_the_mouse(by: [f32; 2]) {
    let mut state = STATE.lock().unwrap();
    state.pushed = [state.pushed[0] + by[0], state.pushed[1] + by[1]];
}

/// Wie weit die Maus seit dem letzten Mal ging, in Punkten; danach steht sie wieder in der Mitte des Fensters. `first`: Sie wird
/// erst dorthin gestellt. Nichts, solange ein anderes Fenster vorn ist.
#[cfg(windows)]
fn hold_the_mouse(first: bool) -> Option<[f32; 2]> {
    let by = keep_the_mouse(first);
    if by.is_none() {
        let_the_mouse_go();
    }
    by
}

#[cfg(windows)]
fn keep_the_mouse(first: bool) -> Option<[f32; 2]> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ClipCursor, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetCursorPos};
    /// Wo sie nach dem Zurückstellen wirklich stand: Ragt das Fenster aus dem Bildschirm, kommt sie nicht bis zur Mitte.
    static RESTS: Mutex<[i32; 2]> = Mutex::new([0; 2]);
    if LEAVE_THE_MOUSE.load(Relaxed) || MENU_OPEN.load(Relaxed) || !wii_input::mouse_points() {
        return None;
    }
    let (mut area, mut at, mut owner) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, POINT { x: 0, y: 0 }, 0);
    // SAFETY: Alle Zeiger zeigen auf eigene Werte; ein Fenster, das es nicht mehr gibt, meldet nur einen Fehler.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || GetWindowThreadProcessId(window, &mut owner) == 0 || owner != GetCurrentProcessId() || GetClientRect(window, &mut area) == 0 {
            return None;
        }
        // Wer gerade am Fensterrahmen zieht, behält die Maus.
        if first && [VK_LBUTTON, VK_RBUTTON].iter().any(|&button| GetAsyncKeyState(i32::from(button)) < 0) {
            return None;
        }
        let mut corner = POINT { x: 0, y: 0 };
        let mut middle = POINT { x: area.right / 2, y: area.bottom / 2 };
        if ClientToScreen(window, &mut corner) == 0 || ClientToScreen(window, &mut middle) == 0 || GetCursorPos(&mut at) == 0 {
            return None;
        }
        // (Bei jedem Lesen: Windows vergisst es, sobald ein anderes Fenster nach vorn kommt.)
        ClipCursor(&RECT { left: corner.x, top: corner.y, right: corner.x + area.right, bottom: corner.y + area.bottom });
        FENCED.store(true, Relaxed);
        let mut rests = RESTS.lock().unwrap();
        let by = [at.x - rests[0], at.y - rests[1]];
        if first || by != [0, 0] {
            SetCursorPos(middle.x, middle.y);
            GetCursorPos(&mut at);
            *rests = [at.x, at.y];
        }
        Some(if first { [0.0; 2] } else { by.map(|v| v as f32) })
    }
}

#[cfg(not(windows))]
fn hold_the_mouse(_first: bool) -> Option<[f32; 2]> {
    None
}

/// Ob gerade eine Kamera läuft: Dann wird gespielt.
pub fn plays() -> bool {
    STATE.lock().unwrap().seen.is_some_and(|(_, at)| at.elapsed() < STILL)
}

/// Das Spiel bewegt diese Kamera; zurück kommt, wie weit sie sich drehen soll.
fn moves(view: View) -> [f32; 2] {
    let mut state = STATE.lock().unwrap();
    if state.view() != view {
        (state.tilt, state.reach, state.centre) = (0.0, 0.0, Centre::No);
    }
    state.seen = Some((view, Instant::now()));
    std::mem::take(&mut state.turn)
}

/// Neigung und Drehung im Kameraobjekt, im Bogenmaß: nach oben und nach links wachsend.
const PITCH: u32 = 0x10;
const YAW: u32 = 0x14;

/// Die Kamera hinter der Figur: (Kamera, Kameraobjekt, Ziel oder 0).
extern "C" fn hle_camera_behind(c: &mut Cpu) {
    let mut turn = moves(View::Behind);
    let (camera, object) = (c.r[3], c.r[4]);
    // Die Kamera ist gegenüber ihm um eine halbe Drehung gedreht.
    let behind = followed(c, camera).map(|player| c.mem.rf32(player + 0x38A4) + std::f32::consts::PI);
    let was = {
        let mut state = STATE.lock().unwrap();
        if turn != [0.0; 2] || !SHOOTER.load(Relaxed) {
            state.centre = Centre::No;
        } else if let (Centre::Asked, Some(behind)) = (state.centre, behind) {
            state.centre = Centre::To(behind, Instant::now());
        }
        if let Centre::To(goal, since) = state.centre {
            let left = around(goal - c.mem.rf32(object + YAW));
            turn[0] = -(left * 0.25).clamp(-0.3, 0.3);
            state.tilt *= 0.75;
            // (Läuft er quer, dreht das Spiel dagegen, und sie käme nie an.)
            if left.abs() < 0.01 && state.tilt.abs() < 0.01 || since.elapsed() > Duration::from_millis(900) {
                (state.centre, state.tilt) = (Centre::No, 0.0);
            }
        }
        state.turn = turn;
        state.shoulder
    };
    // Steht sie nah hinter ihm, darf sie auch nur wenig daneben stehen, sonst fiele er aus dem Bild.
    let far = followed(c, camera).map_or(0.0, |player| {
        let (he, it) = (place(c, player + POSITION), place(c, object + 4));
        (he[0] - it[0]).hypot(he[2] - it[2])
    });
    let shooter = SHOOTER.load(Relaxed);
    let wanted = if shooter { SHOULDER * (far / (3.0 * FURTHER)).clamp(0.2, 1.0) } else { 0.0 };
    let shoulder = if wanted == 0.0 && was < 0.01 { 0.0 } else { was + (room(c, camera, object, wanted) - was) * 0.2 };
    STATE.lock().unwrap().shoulder = shoulder;
    // So weit und so nah darf sie sein.
    let reach = [camera + 0x10B8, camera + 0x10BC];
    let before = reach.map(|at| c.mem.rf32(at));
    for (at, value) in reach.into_iter().zip(before) {
        c.mem.wf32(at, value * distance() * (1.0 + (FURTHER - 1.0) * shoulder / SHOULDER));
    }
    // Das Spiel richtet sie selbst auf einen Punkt über ihm: Kippen heißt, sie und diesen Punkt zu heben oder zu senken.
    let tilt = tilt(turn[1], shooter);
    // Am Bildrand dreht das Spiel die Kamera zum Punkt, nicht dorthin, wohin er im Laufen leuchtet.
    let shine = STATE.lock().unwrap().shine.map(|point| (point, place(c, SHINE)));
    if let Some((point, _)) = shine {
        write(c, SHINE, point);
    }
    beside(c, camera, object, shoulder, |c| original(0x8000_b20c, c));
    if let Some((_, lit)) = shine {
        write(c, SHINE, lit);
    }
    if let Some(player) = followed(c, camera).filter(|_| shoulder > 0.0 || tilt != 0.0) {
        let [x, y, z] = right_of(place(c, player + POSITION), c.mem.rf32(object + YAW), shoulder);
        let it = place(c, object + 4);
        let far = (it[0] - x).hypot(it[2] - z);
        let eased = {
            let mut state = STATE.lock().unwrap();
            state.reach = ease(state.reach, far);
            state.reach
        };
        if far > 0.01 && eased != far {
            let part = eased / far;
            call_with(c, 0x800e_b774, object, [x + (it[0] - x) * part, it[1], z + (it[2] - z) * part]);
        }
        let up = if tilt == 0.0 { 0.0 } else { lift(tilt, c.mem.rf32(camera + STANDS_HIGH), eased) + eased * tilt.tan() };
        call_with(c, 0x800e_b654, object, [x, y + c.mem.rf32(camera + SEES_HIGH) + up, z]);
        crate::qol::call(c, 0x800e_bac0, &[object]);
    }
    for (at, value) in reach.into_iter().zip(before) {
        c.mem.wf32(at, value);
    }
    STATE.lock().unwrap().turn = [0.0; 2];
}

/// So weit kippt die Kamera hinter ihm nach oben und unten.
const TILT: [f32; 2] = [0.6, 0.7];

/// Wie hoch über seinen Füßen sie steht und wohin sie sieht, im Kameraobjekt.
const STANDS_HIGH: u32 = 0x10A8;
const SEES_HIGH: u32 = 0x10AC;

/// In engen Räumen springt der Abstand, den das Spiel erlaubt, von Bild zu Bild. Sie fährt weich mit: schnell heran, langsam zurück.
fn ease(now: f32, wanted: f32) -> f32 {
    const NEARER: f32 = 0.2;
    const AWAY: f32 = 0.07;
    if now == 0.0 { wanted } else { wanted.clamp(now - NEARER, now + AWAY) }
}

/// Ruft `address(Kameraobjekt, x, y, z)`: 800eb774 stellt sie dorthin, 800eb654 richtet sie darauf.
fn call_with(c: &mut Cpu, address: u32, object: u32, at: [f32; 3]) {
    let saved = c.save_registers();
    c.r[3] = object;
    for (i, value) in at.into_iter().enumerate() {
        (c.f[i + 1].0, c.f[i + 1].1) = (f64::from(value), f64::from(value));
    }
    c.lr = 0;
    c.call_indirect(address);
    c.restore_registers(&saved);
}

/// Kippt sie um `up` weiter. Der Zeiger bleibt dabei immer in der Mitte; bis zu den Füßen reicht der Blick aus den Augen.
fn tilt(up: f32, shooter: bool) -> f32 {
    let mut state = STATE.lock().unwrap();
    let wanted = if shooter { state.tilt + up } else { state.tilt * 0.8 };
    state.tilt = if !shooter && wanted.abs() < 0.01 { 0.0 } else { wanted.clamp(-TILT[1], TILT[0]) };
    state.tilt
}

/// Sieht sie nach unten, steigt sie über ihn, sieht sie nach oben, sinkt sie: So bleibt er im Bild. Steht sie nah hinter ihm, weniger, sonst
/// füllte er es.
fn lift(tilt: f32, high: f32, reach: f32) -> f32 {
    /// Anteile eines ganzen Kreisbogens um ihn, und näher kommt sie dem Boden nicht.
    const SINKS: f32 = 0.4;
    const RISES: f32 = 0.65;
    const LOWEST: f32 = 0.6;
    let arc = tilt.tan() * reach.min(3.5);
    if tilt > 0.0 { -(arc * SINKS).min((high - LOWEST).max(0.0)) } else { -arc * RISES }
}

/// Zielen wie im Shooter: Die Kamera sieht ihm über die rechte Schulter, so viele Meter neben und so viel weiter hinter ihm als sonst.
const SHOULDER: f32 = 0.65;
const FURTHER: f32 = 1.15;
const POSITION: u32 = 0x3894;

/// Der Spieler dieser Kamera.
fn followed(c: &Cpu, camera: u32) -> Option<u32> {
    Some(c.mem.r32(camera + 0xFD8)).filter(|&player| player != 0)
}

/// So viele Meter rechts neben ihm, wie die Kamera ihn sieht.
fn right_of([x, y, z]: [f32; 3], yaw: f32, by: f32) -> [f32; 3] {
    [x + yaw.cos() * by, y, z - yaw.sin() * by]
}

/// Solange `game` läuft, steht er für das Spiel neben sich: Um diesen Punkt kreist die Kamera.
fn beside(c: &mut Cpu, camera: u32, object: u32, by: f32, game: impl FnOnce(&mut Cpu)) {
    let Some(player) = followed(c, camera).filter(|_| by > 0.0) else { return game(c) };
    let bits = [0, 4, 8].map(|i| c.mem.r32(player + POSITION + i));
    let at = right_of(place(c, player + POSITION), c.mem.rf32(object + YAW), by);
    write(c, player + POSITION, at);
    game(c);
    for (i, value) in bits.into_iter().enumerate() {
        c.mem.w32(player + POSITION + 4 * i as u32, value);
    }
}

/// Wie weit rechts neben ihm, höchstens `wanted`, die Kamera noch stehen darf: Das Spiel kennt dafür eine eigene Fläche.
fn room(c: &mut Cpu, camera: u32, object: u32, wanted: f32) -> f32 {
    const STEPS: u32 = 5;
    const FLOORS: u32 = 0x5538;
    let Some(player) = followed(c, camera).filter(|_| wanted > 0.0) else { return 0.0 };
    let (floors, area) = (c.mem.r32(c.r[13].wrapping_sub(FLOORS)), c.mem.r32(camera + 0xFE0));
    let (he, yaw) = (place(c, player + POSITION), c.mem.rf32(object + YAW));
    let frame = c.r[1];
    // Platz für einen Punkt und eine Höhe auf dem Stapel des Spiels.
    c.r[1] = frame - 0x60;
    c.mem.w32(frame - 0x60, frame);
    let (point, height) = (frame - 0x40, frame - 0x30);
    let floor = if floors == 0 { 0 } else { crate::qol::call(c, 0x8002_34f4, &[floors, 1, area, 0]) };
    let mut free = 0.0;
    for step in 1..=STEPS {
        let by = wanted * step as f32 / STEPS as f32;
        write(c, point, right_of(he, yaw, by));
        c.mem.wf32(height, he[1]);
        if floor == 0 || crate::qol::call(c, 0x8002_1480, &[floor, point, height, 1]) == 0 || (c.mem.rf32(height) - he[1]).abs() > 0.5 {
            break;
        }
        free = by;
    }
    c.r[1] = frame;
    free
}

/// Ein Ereignis beginnt: Schulter und Neigung laufen weich aus, statt dass sie in die des Spiels springt.
fn place_softly(c: &mut Cpu, camera: u32, object: u32) {
    let (was, tilt, reach) = {
        let mut state = STATE.lock().unwrap();
        state.tilt = if state.tilt.abs() < 0.02 { 0.0 } else { state.tilt * 0.85 };
        (if state.shoulder < 0.02 { 0.0 } else { state.shoulder * 0.85 }, state.tilt, if state.reach == 0.0 { 2.0 } else { state.reach })
    };
    let shoulder = if was == 0.0 { 0.0 } else { was.min(room(c, camera, object, was)) };
    STATE.lock().unwrap().shoulder = shoulder;
    let height = c.f[1].0 as f32;
    let up = if tilt == 0.0 { 0.0 } else { lift(tilt, height, reach) };
    (c.f[1].0, c.f[1].1) = (f64::from(height + up), f64::from(height + up));
    let farthest = c.mem.rf32(camera + 0x10BC);
    c.mem.wf32(camera + 0x10BC, farthest * distance() * (1.0 + (FURTHER - 1.0) * shoulder / SHOULDER));
    beside(c, camera, object, shoulder, |c| original(0x8000_c000, c));
    c.mem.wf32(camera + 0x10BC, farthest);
    if let Some(player) = followed(c, camera).filter(|_| tilt != 0.0) {
        let [x, y, z] = right_of(place(c, player + POSITION), c.mem.rf32(object + YAW), shoulder);
        let it = place(c, object + 4);
        let up = up + (it[0] - x).hypot(it[2] - z) * tilt.tan();
        call_with(c, 0x800e_b654, object, [x, y + c.mem.rf32(camera + SEES_HIGH) + up, z]);
        crate::qol::call(c, 0x800e_bac0, &[object]);
    }
}

/// Setzt sie auf ihren Platz, nachdem das Spiel sie nach dem Zeiger gedreht hat.
extern "C" fn hle_camera_place(c: &mut Cpu) {
    const FOLLOWS: u32 = 0x8000_b9a4;
    /// Ein Ereignis nimmt die Steuerung weg, und das Spiel stellt sie ohne `8000b20c` hin.
    const HELD_BY_THE_GAME: u32 = 0x8000_920c;
    /// Der Platz im Bild davor, im Rahmen des Aufrufers.
    const BEFORE: u32 = 0x1A0;
    let mut turned = false;
    let mut right = 0.0;
    if c.lr == FOLLOWS {
        [right, _] = std::mem::take(&mut STATE.lock().unwrap().turn);
        let yaw = c.r[4] + YAW;
        c.mem.wf32(yaw, c.mem.rf32(yaw) - right);
        let state = STATE.lock().unwrap();
        let height = c.f[1].0 as f32;
        let height = f64::from(height + if state.tilt == 0.0 { 0.0 } else { lift(state.tilt, height, if state.reach == 0.0 { 2.0 } else { state.reach }) });
        (c.f[1].0, c.f[1].1) = (height, height);
        turned = right != 0.0 || state.tilt != 0.0;
    }
    let frame = c.r[1];
    let (camera, object) = (c.r[3], c.r[4]);
    let shoulder = STATE.lock().unwrap().shoulder;
    // (Aus `8000b20c` heraus steht er schon daneben, aber noch nach der alten Drehung.)
    let he = followed(c, camera).filter(|_| c.lr == FOLLOWS && shoulder > 0.0).map(|player| (player, place(c, player + POSITION)));
    if let Some((player, at)) = he {
        let yaw = c.mem.rf32(object + YAW);
        let middle = right_of(at, yaw + right, -shoulder);
        write(c, player + POSITION, right_of(middle, yaw, shoulder));
        original(0x8000_c000, c);
    } else if c.lr == HELD_BY_THE_GAME && (shoulder > 0.0 || STATE.lock().unwrap().tilt != 0.0) {
        place_softly(c, camera, object);
    } else {
        // (Aus `8000b20c` heraus ist der Abstand schon eingestellt.)
        let farthest = c.mem.rf32(camera + 0x10BC);
        if c.lr != FOLLOWS {
            c.mem.wf32(camera + 0x10BC, farthest * distance());
        }
        beside(c, camera, object, shoulder, |c| original(0x8000_c000, c));
        c.mem.wf32(camera + 0x10BC, farthest);
    }
    if turned {
        // Unter einem Zentimeter Weg stellt das Spiel die Kamera zurück: Langsames Drehen käme nie an.
        c.mem.wf32(frame + BEFORE, c.mem.rf32(frame + BEFORE) + 1.0);
    }
}

/// `(Spieler, Winkel)`: ob er sich zu dieser Richtung umdreht. Sonst geht er rückwärts oder seitwärts.
extern "C" fn hle_turns_round(c: &mut Cpu) {
    original(0x800d_c7e8, c);
    if FREE_WALK.load(Relaxed) {
        c.r[3] = 1;
    }
}

/// So lange nach dem Zielen dreht er sich noch zum Licht.
const AIMS: Duration = Duration::from_millis(1200);
/// Und so lange nach einem Schlag, auch im Lauf.
const STRIKES: Duration = Duration::from_millis(350);

/// `(Spieler)`: hält die Lampe in Richtung des Zeigers. Kann der Oberkörper nicht weiter, dreht es den ganzen Körper zum Licht.
/// Beim freien Laufen bleibt der Körper, wo er ist, sonst wäre jeder Schritt von der Kamera weg gleich wieder zu Ende.
extern "C" fn hle_lamp(c: &mut Cpu) {
    const ROTATION: u32 = 0x38A0;
    const STEPS: u32 = 0x3948;
    const TURNING: u32 = 0x400;
    /// So weit dreht sich der Oberkörper allein, im Bogenmaß.
    const TWIST: u32 = 0x5370 - 4;
    const TIGHT: f32 = 0.2;
    /// Wie er die Waffe hält.
    const WEAPON: u32 = 0x59D4;
    const BOW: u32 = 4;
    /// So weit dreht er sich je Bild zum Punkt um: eine halbe Drehung in rund einer Drittelsekunde.
    const TURNS: f32 = 0.3;
    let player = c.r[3];
    let (free, shooter) = (FREE_WALK.load(Relaxed), SHOOTER.load(Relaxed));
    let (walks, aims, strikes) = {
        let state = STATE.lock().unwrap();
        // Beim freien Laufen schlägt er dorthin, wohin er gerade steht oder läuft. Nur der Bogen zielt immer auf den Punkt.
        let to_the_point = !free || c.mem.r32(player + WEAPON) == BOW;
        let struck = |within| to_the_point && state.struck.is_some_and(|at| at.elapsed() < within);
        let strikes = shooter && struck(STRIKES);
        (state.walks && !strikes, state.aimed.is_some_and(|at| at.elapsed() < AIMS) || struck(AIMS), strikes)
    };
    let stays = free && (walks || !aims);
    let target = (free || shooter).then(|| {
        let twist = c.mem.rf32(c.r[13].wrapping_sub(TWIST));
        // (Während des Schlags dreht das Spiel ihn nicht mehr: Er muss gleich richtig stehen.)
        let turns = if stays { 0.0 } else if strikes { f32::MAX } else { TURNS + if shooter { twist.min(TIGHT) } else { twist } };
        steady_light(c, player, turns)
    });
    if stays {
        let (rotation, steps) = (player + ROTATION, player + STEPS);
        let (before, turning) = ([0, 4, 8].map(|i| c.mem.r32(rotation + i)), c.mem.r32(steps) & TURNING);
        original(0x800d_c900, c);
        if c.mem.r32(rotation + 4) != before[1] {
            for (i, value) in before.into_iter().enumerate() {
                c.mem.w32(rotation + 4 * i as u32, value);
            }
            crate::qol::call(c, 0x800c_8cc0, &[player, rotation]);
            c.mem.w32(steps, c.mem.r32(steps) & !TURNING | turning);
        }
    } else if shooter && aims && !walks {
        let twist = c.r[13].wrapping_sub(TWIST);
        let before = c.mem.rf32(twist);
        c.mem.wf32(twist, before.min(TIGHT));
        original(0x800d_c900, c);
        c.mem.wf32(twist, before);
    } else {
        original(0x800d_c900, c);
    }
    // (Leuchtet er woandershin, gilt das auch für den Schein an den Wänden, den das Spiel danach setzt.)
    if let Some(Some(target)) = target {
        write(c, player + LIGHT, target);
    }
}

/// `(Licht, Hand, Richtung, ..)`: Der Schein geht von der Hand aus, aber in der Richtung, in die die Kamera zeigt. Leuchtet er in
/// Laufrichtung, muss auch der Schein dorthin.
extern "C" fn hle_beam(c: &mut Cpu) {
    const LAMP: u32 = 0x8001_bcac;
    let lights = STATE.lock().unwrap().lights.filter(|(_, at)| at.elapsed() < Duration::from_millis(100));
    if let Some((target, _)) = lights.filter(|_| c.lr == LAMP) {
        let (hand, way) = (place(c, c.r[4]), c.r[5]);
        let to = [0, 1, 2].map(|i| target[i] - hand[i]);
        let long = to.iter().map(|v| v * v).sum::<f32>().sqrt();
        if long > 0.01 {
            write(c, way, to.map(|v| v / long));
        }
    }
    original(0x8002_6778, c);
}

/// `()`: ob man durch seine Augen sieht. Zum Laufen fragt das Spiel danach und bleibt dann stehen; mit „Freies Laufen“ geht er weiter.
/// (Nicht beim Angreifen: A greift in diesem Blick nach Dingen.)
extern "C" fn hle_eyes_on(c: &mut Cpu) {
    const WALKING: [u32; 3] = [0x800d_72cc, 0x800d_7cc0, 0x800d_9bd0];
    let walks = FREE_WALK.load(Relaxed) && WALKING.contains(&c.lr);
    original(0x8001_9ec0, c);
    if walks {
        c.r[3] = 0;
    }
}

/// Wohin der Zeiger im Raum trifft, im Spielobjekt.
const SHINE: u32 = 0x8030_4768 + 0x1_0000 + 0x1050 + 0x1910 + 4;

/// Wohin die Lampe leuchten soll, im Spielerobjekt.
const LIGHT: u32 = 0x1_0000 - 0x46CC;

fn place(c: &Cpu, at: u32) -> [f32; 3] {
    [0, 4, 8].map(|i| c.mem.rf32(at + i))
}

fn write(c: &mut Cpu, at: u32, [x, y, z]: [f32; 3]) {
    for (i, value) in [x, y, z].into_iter().enumerate() {
        c.mem.wf32(at + 4 * i as u32, value);
    }
}

/// Rückt das Lichtziel für die neue Steuerung zurecht und gibt das des Spiels zurück, wenn es danach wieder gelten soll. `turns`: So weit
/// darf es neben ihm liegen, damit er sich nur so schnell umdreht; 0 heißt, der Körper dreht sich nicht mit.
fn steady_light(c: &mut Cpu, player: u32, turns: f32) -> Option<[f32; 3]> {
    /// Ob das Spiel die Lampe gerade führt. Sonst dreht es ihn nicht, und es gibt nichts zu richten.
    const LEADS: u32 = 0x1_0000 - 0x46CF;
    STATE.lock().unwrap().shine = None;
    if c.mem.r8(player + LEADS) == 0 {
        let mut state = STATE.lock().unwrap();
        (state.lights, state.away) = (None, 0.0);
        return None;
    }
    const TURNED: u32 = 0x38A4;
    /// Wohin die Kamera sieht, und wo sie steht.
    const SEES: u32 = 0x8030_8420;
    const EYE: u32 = SEES + 0x1C;
    let (old, he) = (place(c, player + LIGHT), place(c, player + POSITION));
    let turned = c.mem.rf32(player + TURNED);
    let (sees, eye) = (place(c, SEES), place(c, EYE));
    let (new, elsewhere) = {
        let mut state = STATE.lock().unwrap();
        // (Durch seine Augen steht die Kamera in ihm.)
        let camera = (state.view() == View::Behind).then_some([sees, eye]);
        let (new, elsewhere) = steady(old, he, turned, camera, turns, &mut state.away);
        // (Durch seine Augen leuchtet er immer dorthin, wohin man sieht.)
        let eyes = state.view() == View::Eyes;
        if eyes {
            state.away = 0.0;
        }
        let elsewhere = elsewhere && !eyes;
        state.lights = elsewhere.then(|| (new, Instant::now()));
        (new, elsewhere)
    };
    write(c, player + LIGHT, new);
    if elsewhere {
        // Danach richtet das Spiel den Schein an den Wänden.
        let shine = place(c, SHINE);
        STATE.lock().unwrap().shine = Some(shine);
        write(c, SHINE, new);
    }
    (!elsewhere).then_some(old)
}

/// Ein Winkel zwischen -π und π.
fn around(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// Trifft der Strahl aus der Kamera etwas zwischen ihr und ihm, läge das Ziel hinter ihm, und er drehte sich zur Kamera um: Dann gilt ein
/// Punkt weiter hinten auf demselben Strahl. Und läuft er zur Seite oder auf
/// die Kamera zu, leuchtet er dorthin, wohin er läuft, nicht hinter sich.
fn steady(light: [f32; 3], he: [f32; 3], turned: f32, camera: Option<[[f32; 3]; 2]>, turns: f32, away: &mut f32) -> ([f32; 3], bool) {
    const FAR: f32 = 10.0;
    /// So weit neben seiner Richtung darf der Punkt liegen; wer schon anders leuchtet, bleibt etwas länger dabei.
    const REACHES: [f32; 2] = [1.2, 0.95];
    /// Je Bild.
    const SWINGS: f32 = 0.15;
    /// So hoch hält er die Lampe.
    const HELD: f32 = 1.0;
    let mut light = light;
    if let Some([sees, eye]) = camera {
        let ahead = [sees[0] - eye[0], sees[2] - eye[2]];
        let long = ahead[0].hypot(ahead[1]);
        let ray = [0, 1, 2].map(|i| light[i] - eye[i]);
        let length = ray.iter().map(|v| v * v).sum::<f32>().sqrt();
        if long > 0.01 && length > 0.01 && ((light[0] - he[0]) * ahead[0] + (light[2] - he[2]) * ahead[1]) / long < 0.5 {
            light = [0, 1, 2].map(|i| eye[i] + ray[i] / length * FAR);
        }
    }
    let to = [light[0] - he[0], light[2] - he[2]];
    let by = around(to[0].atan2(to[1]) - turned);
    let limit = if *away > 0.5 { REACHES[1] } else { REACHES[0] };
    *away = if turns > 0.0 {
        0.0
    } else if by.abs() > limit {
        (*away + SWINGS).min(1.0)
    } else {
        (*away - SWINGS).max(0.0)
    };
    let elsewhere = *away > 0.0 || turns > 0.0 && by.abs() > turns;
    if elsewhere {
        let (beside, level) = if turns > 0.0 { (by.clamp(-turns, turns), 1.0) } else { (by.clamp(-REACHES[0], REACHES[0]) * (1.0 - *away), *away) };
        let way = turned + beside;
        let wide = to[0].hypot(to[1]).max(2.0);
        light = [he[0] + way.sin() * wide, light[1] + (he[1] + HELD - light[1]) * level, he[2] + way.cos() * wide];
    }
    (light, elsewhere)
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
        let turned: f32 = (0..30).map(|_| aim.pad(View::Behind, [0.0; 2], [1.0, 0.0], false, DT)[0]).sum();
        assert!((turned - TURN).abs() < 0.01);
        // Voraus, aber nie so weit, dass das Spiel die Kamera selbst dreht.
        assert!(aim.at[0] > 0.3 && aim.at[0] < 0.5);
        for _ in 0..60 {
            assert_eq!(aim.pad(View::Behind, [1.0, 1.0], [0.1, 0.0], false, DT), [0.0; 2]);
        }
        assert!(aim.at[0].abs() < 0.01);
        // Hoch und runter bleibt sie, wo sie ist.
        for _ in 0..10 {
            aim.pad(View::Behind, [0.0; 2], [0.0, 1.0], false, DT);
        }
        let high = aim.at[1];
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], false, DT);
        assert!(high < -0.3 && aim.at[1] == high);
        // Auch wenn das Spiel kurz stockt, aber nicht nach einem Menü.
        aim.pad(View::Menu, [0.0; 2], [0.0; 2], false, 0.1);
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], false, DT);
        assert_eq!(aim.at[1], high);
        for _ in 0..30 {
            aim.pad(View::Menu, [0.0; 2], [0.0; 2], false, DT);
        }
        aim.pad(View::Behind, [0.0; 2], [0.0; 2], false, DT);
        assert_eq!(aim.at[1], 0.0);
    }

    #[test]
    fn as_in_a_shooter_a_light_push_turns_the_camera_and_the_lamp_stays_in_the_middle() {
        let mut aim = Aim { at: [0.3, 0.0], ..Aim::default() };
        let light: f32 = (0..60).map(|_| aim.pad(View::Behind, [0.0; 2], [0.4, 0.0], true, DT)[0]).sum();
        let full: f32 = (0..60).map(|_| aim.pad(View::Behind, [0.0; 2], [1.0, 0.0], true, DT)[0]).sum();
        assert!(light > 0.1 && full > 3.0 * light && aim.at[0].abs() < 0.01, "{light} {full} {:?}", aim.at);
    }

    #[test]
    fn as_in_a_shooter_the_pointer_goes_on_where_the_view_cannot() {
        let mut aim = Aim::default();
        for _ in 0..60 {
            let [_, up] = aim.pad(View::Eyes, [0.0; 2], [0.0, -1.0], true, DT);
            aim.stopped(up);
        }
        assert!(aim.at[1] > 0.7, "{:?}", aim.at);
        for _ in 0..30 {
            aim.pad(View::Eyes, [0.0; 2], [0.0; 2], true, DT);
        }
        assert!(aim.at[1] > 0.7, "Er bleibt dort: {:?}", aim.at);
        let up: f32 = (0..60).map(|_| aim.pad(View::Eyes, [0.0; 2], [0.0, 1.0], true, DT)[1]).sum();
        assert!(aim.at[1].abs() < 0.01 && up > 0.5, "{:?} {up}", aim.at);
    }

    #[test]
    fn something_between_him_and_the_camera_does_not_turn_him_round() {
        // Die Kamera sieht nach +z, er steht zwei Meter vor ihr, der Strahl endet nach einem.
        let (he, sees, eye) = ([0.0, 0.0, 2.0], [0.0, 1.5, 2.0], [0.0, 1.5, 0.0]);
        let light = steady([0.0, 1.5, 1.0], he, 0.0, Some([sees, eye]), 0.5, &mut 0.0).0;
        assert!(light[2] > 9.0, "{light:?}");
        let before = [0.3, 1.0, 7.0];
        assert_eq!(steady(before, he, 0.0, Some([sees, eye]), 0.5, &mut 0.0).0, before);
    }

    #[test]
    fn he_turns_round_to_the_point_step_by_step() {
        let (he, camera, point) = ([0.0, 0.0, 2.0], Some([[0.0, 1.5, 2.0], [0.0, 1.5, 0.0]]), [0.2, 1.5, 9.0]);
        let (mut turned, mut pictures) = (std::f32::consts::PI, 0);
        while steady(point, he, turned, camera, 0.5, &mut 0.0).1 {
            let light = steady(point, he, turned, camera, 0.5, &mut 0.0).0;
            let to = (light[0] - he[0]).atan2(light[2] - he[2]);
            // Das Spiel dreht ihn, bis das Ziel 0,2 neben ihm liegt.
            turned = to + 0.2_f32.copysign((turned - to + 9.42478).rem_euclid(6.28319) - 3.14159);
            pictures += 1;
            assert!(pictures < 20);
        }
        assert!((7..=11).contains(&pictures), "{pictures}");
    }

    #[test]
    fn he_lights_where_he_runs_and_the_point_when_he_runs_towards_it() {
        // Die Kamera sieht nach +z, der Punkt liegt weit vor ihr.
        let (he, camera, point) = ([0.0, 0.0, 2.0], Some([[0.0, 1.5, 2.0], [0.0, 1.5, 0.0]]), [0.2, 1.5, 9.0]);
        let lit = |turned: f32, away: &mut f32| (0..20).map(|_| steady(point, he, turned, camera, 0.0, away).0).last().unwrap();
        let mut away = 0.0;
        assert_eq!(lit(0.3, &mut away), point);
        assert!(lit(std::f32::consts::PI, &mut away)[2] < he[2] - 1.0, "auf die Kamera zu");
        let side = lit(std::f32::consts::FRAC_PI_2, &mut away);
        assert!(side[0] > 1.0 && (side[2] - he[2]).abs() < 0.1, "zur Seite: {side:?}");
        assert_eq!(steady(point, he, std::f32::consts::PI, camera, f32::MAX, &mut away).0, point, "Wer schlägt, steht gleich richtig");
    }

    #[test]
    fn turning_the_controller_turns_the_camera_or_points() {
        let mut aim = Aim::default();
        // Zwei halbe Bilder sind 35 Grad, zur Seite mit dem Controller das Dreifache.
        let [right, up] = aim.gyro(View::Behind, [2.0, -2.0], true, true);
        assert!((right.to_degrees() - 105.0).abs() < 0.1 && (up.to_degrees() - 35.0).abs() < 0.1);
        assert_eq!(aim.at, [0.0; 2]);
        assert_eq!(aim.gyro(View::Behind, [0.3, 0.2], false, true), [0.0; 2]);
        assert_eq!(aim.at, [0.3, 0.2]);
        aim.gyro(View::Eyes, [5.0, 5.0], false, true);
        assert_eq!(aim.at, [HIGHEST; 2]);
        aim.home();
        assert_eq!(aim.at, [0.0; 2]);
        // In Menüs zeigt er, auch wenn sonst die Kamera folgt, und bleibt im Bild.
        assert_eq!((aim.gyro(View::Menu, [0.5, -0.25], true, true), aim.at), ([0.0; 2], [0.5, -0.25]));
        aim.gyro(View::Menu, [3.0, 3.0], true, true);
        assert_eq!(aim.at, [0.98; 2]);
    }

    #[test]
    fn a_worn_stick_still_makes_him_run() {
        let far = |v: [f32; 2]| { let [x, y] = full_push(v); x.hypot(y) };
        assert!(far([0.82, 0.0]) > 0.99 && far([0.6, 0.6]) > 0.99 && far([1.0, 0.0]) < 1.001);
        assert!(far([0.5, 0.0]) < 0.7 && full_push([0.0; 2]) == [0.0; 2]);
    }

    #[test]
    fn both_sticks_move_the_cursor_in_menus_as_far_as_the_edge() {
        for (walk, look) in [([1.0, 0.0], [0.0; 2]), ([0.0; 2], [1.0, 0.0])] {
            let mut aim = Aim::default();
            for _ in 0..60 {
                assert_eq!(aim.pad(View::Menu, walk, look, false, DT), [0.0; 2]);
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
                assert_eq!(aim.pad(view, [0.0; 2], [0.5, 0.0], false, DT)[0], 0.0);
            }
            let there = aim.at[0];
            assert!(there > 0.05 && there < LEAN);
            for _ in 0..60 {
                aim.pad(view, [0.0; 2], [0.0; 2], false, DT);
            }
            assert_eq!(aim.at[0], there);
            // Am Rand seines Feldes nimmt er die Kamera mit.
            let turned: f32 = (0..90).map(|_| aim.pad(view, [0.0; 2], [0.5, 0.0], false, DT)[0]).sum();
            assert!(turned > 0.2 && aim.at[0] <= LEAN, "{turned} {:?}", aim.at);
        }
        // Wo der Blick nicht weiter hinunter kann, geht der Zeiger hinunter, und mit dem Stick wieder hinauf.
        let mut aim = Aim::default();
        aim.pad(View::Eyes, [0.0; 2], [0.0, -1.0], false, DT);
        for _ in 0..30 {
            let [_, up] = aim.pad(View::Eyes, [0.0; 2], [0.0, -1.0], false, DT);
            aim.stopped(up);
        }
        assert!(aim.at[1] > 0.7, "{:?}", aim.at);
        let low = aim.at[1];
        aim.pad(View::Eyes, [0.0; 2], [0.0; 2], false, DT);
        assert_eq!(aim.at[1], low);
        aim.pad(View::Eyes, [0.0; 2], [0.0, 0.5], false, DT);
        assert!(aim.at[1] < low);
    }

    #[test]
    fn in_the_eyes_the_stick_turns_both_ways_and_a_tap_points() {
        let mut aim = Aim::default();
        let [right, up] = aim.pad(View::Eyes, [0.0; 2], [0.9, 0.9], false, DT);
        assert!(right > 0.0 && up > 0.0);
        aim.finger(View::Eyes, [0.0; 2], Some([0.6, -0.2]), false, DT);
        assert_eq!(aim.at, [0.6, -0.2]);
        for _ in 0..90 {
            aim.finger(View::Eyes, [0.0; 2], None, false, DT);
        }
        assert!(aim.at[0].abs() < 0.02);
        // Wischen beendet das Zeigen sofort.
        aim.finger(View::Behind, [0.0; 2], Some([0.6, 0.0]), false, DT);
        assert_eq!(aim.finger(View::Behind, [0.1, 0.0], None, false, DT), [0.1, 0.0]);
        assert!(aim.at[0] < 0.6);
    }
}
