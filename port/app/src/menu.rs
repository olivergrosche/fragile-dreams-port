//! Das Komfort-Menü im Spiel: F2, beide Sticks gedrückt, auf dem Tablet ≡ oder die Zurück-Geste.

use crate::mods;
use crate::options::{EXPERIENCE, LINES, Options};
use crate::save::{self, Kept, Saving};
use crate::words::t;
use egui::epaint::{ImageData, Primitive};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, pos2, vec2};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::sync::atomic::Ordering::Relaxed;
use wii_render::pause::{Input, PauseMenu, Pointer, PointerButton, Triangles, Update};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Back,
    SaveNow,
    Language,
    AddTranslation,
    FullScreen,
    Lines,
    Smooth,
    Volume,
    CameraSpeed,
    CameraInvert,
    CameraDistance,
    FreeWalk,
    Shooter,
    Gyro,
    GyroSpeed,
    WiiRemote,
    Tempo,
    Experience,
    SearchHelp,
    TouchSize,
    TouchOpacity,
    StartWindow,
    Quit,
}

const SAVED: [[&str; 2]; 5] = [
    ["Gespeichert auf Platz 1.", "Saved in slot 1."],
    ["Gespeichert auf Platz 2.", "Saved in slot 2."],
    ["Gespeichert auf Platz 3.", "Saved in slot 3."],
    ["Gespeichert auf Platz 4.", "Saved in slot 4."],
    ["Gespeichert auf Platz 5.", "Saved in slot 5."],
];

const PHONE: bool = cfg!(target_os = "android");

/// (Am PC nimmt das Startfenster neue Übersetzungen an, mit der Dateiauswahl von Windows.)
fn rows() -> impl Iterator<Item = Row> {
    all_rows().filter(|row| PHONE || *row != Row::AddTranslation)
}

fn all_rows() -> impl Iterator<Item = Row> {
    use Row::*;
    [Back, SaveNow, Language, AddTranslation, FullScreen, Lines, Smooth, Volume, CameraSpeed, CameraInvert, CameraDistance, FreeWalk, Shooter, Gyro, GyroSpeed, WiiRemote, Tempo, Experience, SearchHelp, TouchSize, TouchOpacity, StartWindow, Quit]
        .into_iter()
        .filter(|row| match row {
            FullScreen | StartWindow | WiiRemote => !PHONE,
            TouchSize | TouchOpacity => PHONE,
            _ => true,
        })
}

/// Was sich schon im Startfenster einstellen lässt.
#[cfg(windows)]
pub fn start_rows() -> impl Iterator<Item = Row> {
    all_rows().filter(|row| !matches!(row, Row::Back | Row::SaveNow | Row::Quit))
}

/// Der nächste Wert einer Liste, `up` aufwärts; am Ende bleibt er.
fn step(list: &[u32], value: u32, up: bool) -> u32 {
    let at = list.iter().position(|&v| v == value).unwrap_or(0);
    list[if up { (at + 1).min(list.len() - 1) } else { at.saturating_sub(1) }]
}

fn slide(value: u32, by: u32, least: u32, most: u32, up: bool) -> u32 {
    if up { (value + by).min(most) } else { value.saturating_sub(by).max(least) }
}

impl Row {
    pub fn label(self) -> &'static str {
        match self {
            Row::Back => t("Zurück zum Spiel", "Back to the game"),
            Row::SaveNow => t("Jetzt speichern", "Save now"),
            Row::Language => t("Sprache", "Language"),
            Row::AddTranslation => t("Übersetzung hinzufügen …", "Add a translation …"),
            Row::FullScreen => t("Vollbild", "Full screen"),
            Row::Lines => t("Auflösung", "Resolution"),
            Row::Smooth => t("Flüssigere Bewegungen", "Smoother motion"),
            Row::Volume => t("Lautstärke", "Volume"),
            Row::CameraSpeed => t("Kameratempo", "Camera speed"),
            Row::CameraInvert => t("Kamera hoch/runter umkehren", "Invert camera up/down"),
            Row::CameraDistance => t("Kameraabstand", "Camera distance"),
            Row::FreeWalk => t("Freies Laufen", "Free running"),
            Row::Shooter => t("Zielen wie im Shooter", "Shooter aiming"),
            Row::Gyro => t("Zielen durch Bewegen", "Gyro aiming"),
            Row::GyroSpeed => t("Tempo beim Bewegen", "Gyro speed"),
            Row::WiiRemote => t("Echte Wii-Fernbedienung", "Real Wii Remote"),
            Row::Tempo => t("Spieltempo", "Game speed"),
            Row::Experience => t("Erfahrung", "Experience"),
            Row::SearchHelp => t("Suchhilfe", "Search help"),
            Row::TouchSize => t("Größe der Knöpfe", "Button size"),
            Row::TouchOpacity => t("Deckkraft der Knöpfe", "Button opacity"),
            Row::StartWindow => t("Startfenster", "Start window"),
            Row::Quit => t("Spiel beenden", "Quit the game"),
        }
    }

    /// Ein Satz dazu, unten im Menü.
    pub fn hint(self) -> &'static str {
        match self {
            Row::Back | Row::FullScreen | Row::Volume | Row::TouchSize | Row::TouchOpacity | Row::Lines => "",
            Row::SaveNow => match save::saving() {
                Saving::Idle => t("Du wählst den Platz. Beim Laden startest du am letzten Eingang.", "You choose the slot. When you load it, you start at the last entrance."),
                Saving::Asked(_) | Saving::Reading(_) | Saving::Writing(..) => t("Speichert, sobald das Spiel weiterläuft …", "Saves as soon as the game goes on …"),
                Saving::Done(slot) => SAVED[slot.clamp(1, 5) as usize - 1][usize::from(t("de", "en") == "en")],
                Saving::NotNow => t("Das geht gerade nicht: nur, wenn du dich frei bewegen kannst.", "Not possible now: only while you can move freely."),
                Saving::Failed => t("Das hat nicht geklappt. Bitte am Lagerfeuer speichern.", "That did not work. Please save at a campfire."),
            },
            Row::Language => t("Gilt ab dem nächsten Start. Automatisch: wie im Spielstand, sonst wie das System.", "From the next start. Automatic: as in your save, otherwise as the system."),
            Row::AddTranslation => mods::said().unwrap_or(t("Ein Archiv (.7z, .zip) für Riivolution, zur europäischen Fassung des Spiels.", "An archive (.7z, .zip) for Riivolution, for the European version of the game.")),
            Row::Smooth => t("Berechnet Bilder zwischen den 30 des Spiels. Reagiert dafür etwas später.", "Makes pictures between the game's 30. It answers a little later in return."),
            Row::Experience => t("So viel mehr bringt jeder besiegte Gegner.", "How much more each beaten enemy brings."),
            Row::CameraSpeed | Row::CameraInvert => t("Für Controller und Touch, beim Zielen wie im Shooter auch für die Maus.", "For gamepad and touch, with shooter aiming for the mouse too."),
            Row::CameraDistance => t("Näher heran stößt die Kamera seltener an, weiter weg sieht man mehr.", "Closer, the camera runs into things less; further away, you see more."),
            Row::FreeWalk => t("Seto läuft in jede Richtung, statt rückwärts zu gehen.", "Seto runs in any direction instead of walking backwards."),
            Row::Shooter => if PHONE { t("Wischen oder rechter Stick drehen Kamera, Lampe und Seto zusammen.", "Swiping or the right stick turns camera, lamp and Seto together.") } else { t("Rechter Stick oder Maus drehen Kamera, Lampe und Seto zusammen.", "Right stick or mouse turn camera, lamp and Seto together.") },
            Row::Gyro | Row::GyroSpeed => if PHONE { t("Tablet oder Controller drehen und neigen, zum feinen Zielen.", "Turn and tilt the tablet or the gamepad to aim finely.") } else { t("Etwa mit dem DualSense. Linken Stick drücken: Zeiger zur Mitte.", "With a DualSense, for example. Press the left stick: pointer to the middle.") },
            Row::WiiRemote => t("Erst per Bluetooth koppeln; mit Nunchuk und Sensorleiste.", "Pair it by Bluetooth first; with Nunchuk and sensor bar."),
            Row::Tempo => t("Alles läuft doppelt so schnell, auch die Filme.", "Everything runs twice as fast, the films too."),
            Row::SearchHelp => t("So laut hörst du das Gesuchte. Plötzlich still: Du stehst davor.", "How loud what you seek is. Suddenly quiet: it is right there."),
            Row::StartWindow => t("Aus: Es geht gleich ins Spiel. Dort steht dieser Schalter im Menü (F2).", "Off: the game starts at once. This switch is in its menu too (F2)."),
            Row::Quit => t("Nicht Gespeichertes geht verloren.", "What is not saved is lost."),
        }
    }

    pub fn value(self, o: &Options) -> String {
        let on = |on: bool| if on { t("An", "On") } else { t("Aus", "Off") }.to_string();
        match self {
            Row::Back | Row::SaveNow | Row::AddTranslation | Row::Quit => String::new(),
            Row::Language if !o.translation.is_empty() => o.translation.clone(),
            Row::Language => [t("Automatisch", "Automatic"), "English", "Deutsch", "Français", t("Japanisch", "Japanese")][o.language.min(4) as usize].into(),
            Row::FullScreen => on(o.full_screen),
            Row::StartWindow => on(o.start_window),
            Row::Lines => format!("{} {}", o.lines, t("Zeilen", "lines")),
            Row::Smooth => on(o.smooth),
            Row::Volume => format!("{} %", o.volume),
            Row::CameraSpeed => format!("{} %", o.camera_speed),
            Row::CameraInvert => on(o.camera_invert),
            Row::CameraDistance => format!("{} %", o.camera_distance),
            Row::FreeWalk => on(o.free_walk),
            Row::Shooter => on(o.shooter),
            Row::Gyro => [t("Aus", "Off"), t("In der Ich-Sicht", "First person"), t("Immer", "Always")][o.gyro.min(2) as usize].into(),
            Row::GyroSpeed => format!("{} %", o.gyro_speed),
            Row::WiiRemote => [t("Aus", "Off"), t("Leiste unten", "Bar below"), t("Leiste oben", "Bar above")][o.wii_remote.min(2) as usize].into(),
            Row::Tempo => format!("{}×", o.tempo),
            Row::Experience => format!("{}×", o.experience),
            Row::SearchHelp => on(o.search_help),
            Row::TouchSize => format!("{} %", o.touch_size),
            Row::TouchOpacity => format!("{} %", o.touch_opacity),
        }
    }

    pub fn change(self, o: &mut Options, up: bool) {
        match self {
            Row::Back | Row::SaveNow | Row::AddTranslation | Row::Quit => {}
            Row::Language => {
                // Erst die Sprachen der Disc, dann die Übersetzungen.
                let added = mods::list();
                let at = if o.translation.is_empty() { o.language as usize } else { 5 + added.iter().position(|name| *name == o.translation).unwrap_or(0) };
                let next = if up { (at + 1).min(4 + added.len()) } else { at.saturating_sub(1) };
                o.translation = if next > 4 { added[next - 5].clone() } else { String::new() };
                o.language = if next > 4 { 0 } else { next as u32 };
            }
            Row::FullScreen => o.full_screen = !o.full_screen,
            Row::StartWindow => o.start_window = !o.start_window,
            Row::Lines => o.lines = step(&LINES, o.lines, up),
            Row::Smooth => o.smooth = !o.smooth,
            Row::Volume => o.volume = slide(o.volume, 10, 0, 100, up),
            Row::CameraSpeed => o.camera_speed = slide(o.camera_speed, 10, 30, 200, up),
            Row::CameraInvert => o.camera_invert = !o.camera_invert,
            Row::CameraDistance => o.camera_distance = slide(o.camera_distance, 10, 60, 160, up),
            Row::FreeWalk => o.free_walk = !o.free_walk,
            Row::Shooter => o.shooter = !o.shooter,
            Row::Gyro => o.gyro = step(&[0, 1, 2], o.gyro, up),
            Row::GyroSpeed => o.gyro_speed = slide(o.gyro_speed, 10, 30, 400, up),
            Row::WiiRemote => o.wii_remote = step(&[0, 1, 2], o.wii_remote, up),
            Row::Tempo => o.tempo = step(&[1, 2], o.tempo, up),
            Row::Experience => o.experience = step(&EXPERIENCE, o.experience, up),
            Row::SearchHelp => o.search_help = !o.search_help,
            Row::TouchSize => o.touch_size = slide(o.touch_size, 10, 60, 160, up),
            Row::TouchOpacity => o.touch_opacity = slide(o.touch_opacity, 10, 20, 100, up),
        }
    }
}

/// Was das Menü gerade zeigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    /// Auf welchen Platz gespeichert wird.
    Slots,
    /// Ob dieser belegte Platz überschrieben wird.
    Sure(u32),
    /// Wie das Speichern ausging.
    Note,
}

fn told(slot: &Option<Kept>) -> String {
    let Some(k) = slot else { return t("leer", "empty").into() };
    let [day, month, year, hour, minute] = k.when;
    let (h, m) = (k.seconds / 3600, k.seconds / 60 % 60);
    let fire = if k.ours { "" } else { t(" · Lagerfeuer", " · campfire") };
    if t("de", "en") == "de" {
        format!("{day:02}.{month:02}.{year}, {hour:02}:{minute:02} · Stufe {} · {h}:{m:02} Std.{fire}", k.level)
    } else {
        format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02} · level {} · {h}:{m:02} h{fire}", k.level)
    }
}

/// Gehaltene Richtungen (hoch, runter, links, rechts): Nach kurzem Warten gelten sie immer wieder.
#[derive(Default)]
pub struct Hold([Option<Instant>; 4]);

impl Hold {
    const WAITS: Duration = Duration::from_millis(400);
    const EVERY: Duration = Duration::from_millis(70);

    /// Welche jetzt noch einmal gelten. `was`: was beim letzten Mal gehalten war.
    pub fn again(&mut self, now: [bool; 4], was: [bool; 4], time: Instant) -> [bool; 4] {
        std::array::from_fn(|i| {
            let due = &mut self.0[i];
            if !now[i] {
                *due = None;
            } else if !was[i] {
                *due = Some(time + Self::WAITS);
            } else if due.is_some_and(|due| due <= time) {
                *due = Some(time + Self::EVERY);
                return true;
            }
            false
        })
    }
}

pub struct Menu {
    data: PathBuf,
    mute: bool,
    /// Ein Testlauf: Sein Fenster bleibt neben dem Bildschirm.
    hidden: bool,
    options: Options,
    open: bool,
    at: usize,
    last: wii_input::Nav,
    hold: Hold,
    ctx: egui::Context,
    /// Die Schriftzeichen, wie egui sie nach und nach anlegt.
    letters: (Vec<u8>, [usize; 2]),
    /// Wo die Zeilen zuletzt standen.
    places: Vec<Rect>,
    clicks: Vec<Pos2>,
    page: Page,
    slots: [Option<Kept>; 5],
    /// Wann die Frage nach dem Überschreiben kam: Ein Doppelklick beantwortet sie nicht.
    asked: Option<Instant>,
}

impl Menu {
    pub fn new(data: PathBuf, options: Options, mute: bool, hidden: bool) -> Menu {
        Menu { data, mute, hidden, options, open: false, at: 0, last: Default::default(), hold: Hold::default(), ctx: egui::Context::default(), letters: (Vec::new(), [0; 2]), places: Vec::new(), clicks: Vec::new(), page: Page::Main, slots: [None; 5], asked: None }
    }

    /// Wählt oder ändert die Zeile und sagt, ob das Spiel enden soll.
    fn act(&mut self, row: Row, up: bool, chosen: bool) -> bool {
        match row {
            Row::Back if chosen => self.open(false),
            // (Ein begonnenes Speichern wird erst fertig; der Hinweis sagt es.)
            Row::SaveNow if chosen && save::saving().runs() => {}
            Row::SaveNow if chosen => {
                self.slots = save::slots(&self.data);
                self.page = Page::Slots;
                self.at = save::likely(&self.slots) as usize - 1;
            }
            #[cfg(target_os = "android")]
            Row::AddTranslation if chosen => crate::android::ask_for_a_translation(),
            Row::Quit => return chosen,
            _ => row.change(&mut self.options, up),
        }
        false
    }

    /// Die Zeilen der Unterseiten; die letzte führt zurück.
    fn lines(&self) -> Vec<(String, String)> {
        match self.page {
            Page::Slots => (1..).zip(&self.slots).map(|(n, slot)| (format!("{} {n}", t("Platz", "Slot")), told(slot))).chain([(t("Zurück", "Back").into(), String::new())]).collect(),
            Page::Sure(_) => vec![(t("Ja, überschreiben", "Yes, overwrite").into(), String::new()), (t("Nein", "No").into(), String::new())],
            Page::Main | Page::Note => Vec::new(),
        }
    }

    /// Wählt eine Zeile einer Unterseite, `None` geht zurück.
    fn choose(&mut self, line: Option<usize>) {
        let (page, at) = match (self.page, line) {
            (Page::Slots, Some(i)) if i < 5 => match self.slots[i] {
                Some(_) => {
                    self.asked = Some(Instant::now());
                    (Page::Sure(i as u32 + 1), 1)
                }
                None => return self.save(i as u32 + 1),
            },
            (Page::Sure(slot), Some(0)) => return self.save(slot),
            (Page::Sure(slot), _) => (Page::Slots, slot as usize - 1),
            _ => (Page::Main, rows().position(|row| row == Row::SaveNow).unwrap_or(0)),
        };
        (self.page, self.at) = (page, at);
    }

    /// (Das Spiel steht, solange das Menü offen ist: Es speichert danach.)
    fn save(&mut self, slot: u32) {
        save::save_now(&self.data, slot, self.slots[slot as usize - 1].is_some());
        self.open(false);
    }

    fn draw(&mut self, size: [f32; 2], pixels_per_point: f32) -> (Vec<Triangles>, bool) {
        let [w, h] = size.map(|v| v / pixels_per_point);
        let all: Vec<Row> = rows().collect();
        let lines = self.lines();
        let Menu { ctx, options, at, places, page, .. } = self;
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))), max_texture_side: Some(2048), ..Default::default() };
        // (Nicht als Vergrößerung: Die rechnete egui in die Größe des Schirms ein, und der Rand schnitte das Menü ab.)
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(pixels_per_point);
        let output = ctx.run(input, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            // Nachtblau und Mondlicht.
            let (gold, blue, pale) = (Color32::from_rgb(214, 190, 120), Color32::from_rgb(142, 184, 226), Color32::from_rgb(226, 232, 230));
            painter.rect_filled(Rect::from_min_size(Pos2::ZERO, vec2(w, h)), Rounding::ZERO, Color32::from_black_alpha(140));
            let s = (h / 720.0).max(0.45);
            let width = (640.0 * s).max(w * 0.42).min(w * 0.92);
            if !lines.is_empty() {
                let (head, row) = (64.0 * s, 48.0 * s);
                let panel = Rect::from_center_size(pos2(w / 2.0, h / 2.0), vec2(width, head + row * lines.len() as f32 + 14.0 * s));
                painter.rect(panel, Rounding::same(6.0 * s), Color32::from_rgba_unmultiplied(16, 22, 40, 240), Stroke::new(2.0 * s, gold));
                let title = if let Page::Sure(slot) = page { format!("{} {slot} {}", t("Platz", "Overwrite slot"), t("überschreiben?", "?").trim()).replace(" ?", "?") } else { t("Auf welchem Platz speichern?", "Save in which slot?").into() };
                painter.text(panel.min + vec2(22.0 * s, head * 0.5), Align2::LEFT_CENTER, title, FontId::proportional(28.0 * s), gold);
                places.clear();
                for (i, (left, right)) in lines.iter().enumerate() {
                    let place = Rect::from_min_size(panel.min + vec2(10.0 * s, head + row * i as f32), vec2(width - 20.0 * s, row));
                    places.push(place);
                    if i == *at {
                        painter.rect_filled(place.shrink2(vec2(0.0, 1.5 * s)), Rounding::same(4.0 * s), Color32::from_rgb(40, 56, 92));
                    }
                    painter.text(place.left_center() + vec2(14.0 * s, 0.0), Align2::LEFT_CENTER, left, FontId::proportional(22.0 * s), if i == *at { Color32::WHITE } else { pale });
                    let mut font = FontId::proportional(18.0 * s);
                    let wide = painter.layout_no_wrap(right.clone(), font.clone(), blue).size().x;
                    font.size *= ((place.width() - 130.0 * s) / wide.max(1.0)).min(1.0);
                    painter.text(place.right_center() - vec2(14.0 * s, 0.0), Align2::RIGHT_CENTER, right, font, blue);
                }
                return;
            }
            if *page == Page::Note {
                let done = matches!(save::saving(), Saving::Done(_));
                let panel = Rect::from_center_size(pos2(w / 2.0, h / 2.0), vec2(width, 200.0 * s));
                painter.rect(panel, Rounding::same(6.0 * s), Color32::from_rgba_unmultiplied(16, 22, 40, 240), Stroke::new(2.0 * s, gold));
                let line = |down: f32, text: &str, big: f32, color: Color32| {
                    // Was zu lang ist, wird kleiner, nicht abgeschnitten.
                    let mut font = FontId::proportional(big * s);
                    let wide = painter.layout_no_wrap(text.into(), font.clone(), color).size().x;
                    font.size *= ((width - 40.0 * s) / wide.max(1.0)).min(1.0);
                    painter.text(pos2(panel.center().x, panel.min.y + down * s), Align2::CENTER_CENTER, text, font, color);
                };
                line(52.0, if done { Row::SaveNow.hint() } else { t("Nicht gespeichert", "Not saved") }, 34.0, gold);
                line(104.0, if done { t("Beim Laden startest du am letzten Eingang.", "When you load it, you start at the last entrance.") } else { Row::SaveNow.hint() }, 20.0, Color32::WHITE);
                line(162.0, if PHONE { t("Weiter: antippen oder A", "Go on: tap or press A") } else { t("Weiter: A, Eingabetaste oder Klick", "Go on: A, Enter or a click") }, 17.0, blue);
                places.clear();
                return;
            }
            let head = 58.0 * s;
            let foot = 48.0 * s;
            let row = ((h * 0.94 - head - foot) / all.len() as f32).min(44.0 * s);
            let tall = head + foot + row * all.len() as f32;
            let panel = Rect::from_center_size(pos2(w / 2.0, h / 2.0), vec2(width, tall));
            painter.rect(panel, Rounding::same(6.0 * s), Color32::from_rgba_unmultiplied(16, 22, 40, 240), Stroke::new(2.0 * s, gold));
            painter.text(panel.min + vec2(22.0 * s, head * 0.5), Align2::LEFT_CENTER, t("Einstellungen", "Settings"), FontId::proportional(28.0 * s), gold);
            places.clear();
            for (i, &item) in all.iter().enumerate() {
                let place = Rect::from_min_size(panel.min + vec2(10.0 * s, head + row * i as f32), vec2(width - 20.0 * s, row));
                places.push(place);
                let here = i == *at;
                if here {
                    painter.rect_filled(place.shrink2(vec2(0.0, 1.5 * s)), Rounding::same(4.0 * s), Color32::from_rgb(40, 56, 92));
                }
                let font = FontId::proportional((row * 0.52).min(22.0 * s));
                painter.text(place.left_center() + vec2(14.0 * s, 0.0), Align2::LEFT_CENTER, item.label(), font.clone(), if here { Color32::WHITE } else { pale });
                let value = item.value(options);
                if !value.is_empty() {
                    let middle = pos2(place.max.x - width * 0.19, place.center().y);
                    painter.text(middle, Align2::CENTER_CENTER, value, font.clone(), blue);
                    let color = if here { blue } else { blue.gamma_multiply(0.4) };
                    for side in [-1.0_f32, 1.0] {
                        let tip = middle + vec2(side * width * 0.165, 0.0);
                        let back = -side * row * 0.2;
                        painter.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(back, -row * 0.18), tip + vec2(back, row * 0.18)], color, Stroke::NONE));
                    }
                }
            }
            let hint = all.get(*at).map_or("", |row| row.hint());
            painter.text(pos2(panel.center().x, panel.max.y - foot * 0.5), Align2::CENTER_CENTER, hint, FontId::proportional((15.0 * s).max(9.0)), pale.gamma_multiply(0.8));
        });
        let mut new_letters = false;
        for (_, delta) in &output.textures_delta.set {
            let ImageData::Font(image) = &delta.image else { continue };
            let bytes = image.pixels.iter().map(|&v| (v.clamp(0.0, 1.0).powf(0.55) * 255.0).round() as u8);
            match delta.pos {
                None => self.letters = (bytes.collect(), image.size),
                Some([x, y]) => {
                    let wide = self.letters.1[0];
                    for (i, byte) in bytes.enumerate() {
                        self.letters.0[(y + i / image.size[0]) * wide + x + i % image.size[0]] = byte;
                    }
                }
            }
            new_letters = true;
        }
        let triangles = self.ctx.tessellate(output.shapes, output.pixels_per_point).into_iter().filter_map(|clipped| {
            let Primitive::Mesh(mesh) = clipped.primitive else { return None };
            let p = pixels_per_point;
            let clip = clipped.clip_rect;
            Some(Triangles {
                clip: [clip.min.x * p, clip.min.y * p, clip.max.x * p, clip.max.y * p],
                vertices: mesh.vertices.iter().map(|v| ([v.pos.x * p, v.pos.y * p], [v.uv.x, v.uv.y], v.color.to_srgba_unmultiplied())).collect(),
                indices: mesh.indices,
            })
        });
        (triangles.collect(), new_letters)
    }
}

impl PauseMenu for Menu {
    fn is_open(&self) -> bool {
        self.open || save::UNSEEN.load(Relaxed)
    }

    fn open(&mut self, open: bool) {
        crate::aim::menu_opens(open);
        self.page = Page::Main;
        self.open = open;
        if open && !save::UNSEEN.load(Relaxed) {
            save::forget_the_old();
        }
        save::UNSEEN.store(false, Relaxed);
        self.clicks.clear();
        self.hold = Hold::default();
        // Was beim Öffnen gehalten wird, ist noch keine Wahl.
        self.last = wii_input::Nav { up: true, down: true, left: true, right: true, accept: true, back: true, ..Default::default() };
    }

    fn pointer(&mut self, pointer: Pointer) {
        if let Pointer::Button { at, button: PointerButton::Primary, down: true } = pointer {
            self.clicks.push(pos2(at[0], at[1]));
        }
    }

    fn bars(&self) -> Option<u32> {
        crate::qol::bars()
    }

    fn update(&mut self, input: Input) -> Update {
        if save::UNSEEN.load(Relaxed) {
            self.open(true);
            self.at = rows().position(|row| row == Row::SaveNow).unwrap_or(0);
            self.page = Page::Note;
        }
        let before = self.options.clone();
        if let Some(name) = mods::added() {
            (self.options.translation, self.options.language) = (name, 0);
        }
        let mut last = std::mem::replace(&mut self.last, input.nav);
        let four = |nav: &wii_input::Nav| [nav.up, nav.down, nav.left, nav.right];
        let [up, down, left, right] = self.hold.again(four(&input.nav), four(&last), Instant::now());
        // Gehalten hält die Wahl am Ende an, und nur Werte in Prozent laufen weiter.
        let count = if self.lines().is_empty() { rows().count() } else { self.lines().len() };
        let slides = rows().nth(self.at).is_some_and(|row| row.value(&self.options).ends_with('%')) && self.page == Page::Main;
        last.up &= !(up && self.at > 0);
        last.down &= !(down && self.at + 1 < count);
        last.left &= !(left && slides);
        last.right &= !(right && slides);
        let nav = input.nav;
        let all: Vec<Row> = rows().collect();
        let mut quit = false;
        if self.page == Page::Note {
            let clicked = !std::mem::take(&mut self.clicks).is_empty();
            if clicked || nav.accept && !last.accept || nav.back && !last.back {
                self.open(false);
                return Update::default();
            }
            let (triangles, new_letters) = self.draw(input.size, input.pixels_per_point);
            return Update { triangles, picture: new_letters.then(|| self.letters.clone()), ..Update::default() };
        }
        if matches!(self.page, Page::Slots | Page::Sure(_)) {
            let count = self.lines().len();
            if nav.up && !last.up {
                self.at = (self.at + count - 1) % count;
            }
            if nav.down && !last.down {
                self.at = (self.at + 1) % count;
            }
            let click = std::mem::take(&mut self.clicks).into_iter().find_map(|at| self.places.iter().position(|place| place.contains(at)));
            let too_soon = matches!(self.page, Page::Sure(_)) && self.asked.is_some_and(|at| at.elapsed() < Duration::from_millis(400));
            if too_soon {
                // Noch der zweite Klick von eben.
            } else if click.is_some() || nav.accept && !last.accept {
                self.choose(Some(click.unwrap_or(self.at)));
            } else if nav.back && !last.back {
                self.choose(None);
            }
            if !self.open {
                return Update::default();
            }
            let (triangles, new_letters) = self.draw(input.size, input.pixels_per_point);
            return Update { triangles, picture: new_letters.then(|| self.letters.clone()), ..Update::default() };
        }
        if nav.up && !last.up {
            self.at = (self.at + all.len() - 1) % all.len();
        }
        if nav.down && !last.down {
            self.at = (self.at + 1) % all.len();
        }
        for (now, was, up, chosen) in [(nav.left, last.left, false, false), (nav.right, last.right, true, false), (nav.accept, last.accept, true, true)] {
            if now && !was {
                quit |= self.act(all[self.at], up, chosen);
            }
        }
        if nav.back && !last.back {
            self.open(false);
        }
        for click in std::mem::take(&mut self.clicks) {
            let Some(i) = self.places.iter().position(|place| place.contains(click)) else { continue };
            self.at = i;
            // Rechts der Wert: links davon kleiner, sonst größer. Zeilen ohne Wert gelten ganz.
            let place = self.places[i];
            let up = click.x >= place.max.x - (place.width() + 20.0) * 0.19;
            quit |= self.act(all[i], up, true);
        }
        let mut update = Update { quit, ..Update::default() };
        if self.options != before {
            self.options.apply(self.mute);
            self.options.save(&self.data);
            let (was, now) = (before.settings(), self.options.settings());
            update.changed = Some(Box::new((was, now)));
            update.cover = (!self.hidden && self.options.full_screen != before.full_screen).then_some(self.options.full_screen);
        }
        if !self.open {
            return update;
        }
        let (triangles, new_letters) = self.draw(input.size, input.pixels_per_point);
        update.triangles = triangles;
        update.picture = new_letters.then(|| self.letters.clone());
        update
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_held_goes_to_the_last_row_and_stays_there() {
        let mut menu = Menu::new(std::env::temp_dir().join("fd-gehalten"), Options::default(), true, true);
        menu.open(true);
        let mut hold = |menu: &mut Menu, down: bool, time: u64| {
            let end = Instant::now() + Duration::from_millis(time);
            while Instant::now() < end {
                let nav = wii_input::Nav { down, ..Default::default() };
                menu.update(Input { nav, pad: true, size: [1280.0, 720.0], pixels_per_point: 1.0 });
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        hold(&mut menu, false, 20);
        hold(&mut menu, true, 200);
        assert_eq!(menu.at, 1);
        hold(&mut menu, true, 400 + 90 * rows().count() as u64);
        assert_eq!(menu.at, rows().count() - 1);
    }

    #[test]
    fn a_held_direction_goes_on_after_a_moment() {
        let (mut hold, start) = (Hold::default(), Instant::now());
        let (down, none) = ([false, true, false, false], [false; 4]);
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(hold.again(down, none, at(0)), none);
        assert_eq!(hold.again(down, down, at(390)), none);
        assert_eq!(hold.again(down, down, at(400)), down);
        assert_eq!(hold.again(down, down, at(450)), none);
        assert_eq!(hold.again(down, down, at(470)), down);
        // Was schon beim Öffnen gehalten war, gilt nicht.
        assert_eq!(Hold::default().again(down, down, at(9000)), none);
    }

    #[test]
    fn a_double_press_never_overwrites_a_slot() {
        let mut menu = Menu::new(std::env::temp_dir().join("fd-kein-stand"), Options::default(), true, true);
        menu.open(true);
        let used = Kept { when: [1, 1, 2026, 0, 0], level: 1, seconds: 60, ours: false };
        (menu.page, menu.slots, menu.at, menu.last) = (Page::Slots, [Some(used); 5], 2, Default::default());
        let mut press = |menu: &mut Menu, accept: bool| {
            let nav = wii_input::Nav { accept, ..Default::default() };
            menu.update(Input { nav, pad: true, size: [1280.0, 720.0], pixels_per_point: 1.0 });
        };
        press(&mut menu, true);
        assert_eq!((menu.page, menu.at), (Page::Sure(3), 1));
        press(&mut menu, false);
        press(&mut menu, true);
        assert_eq!(menu.page, Page::Sure(3), "zu schnell");
        menu.asked = None;
        press(&mut menu, false);
        press(&mut menu, true);
        assert_eq!((menu.page, menu.open), (Page::Slots, true), "Vorgabe ist Nein");
    }

    #[test]
    fn values_stop_at_their_ends_and_every_row_can_be_drawn() {
        let mut o = Options::default();
        for _ in 0..20 {
            Row::Volume.change(&mut o, false);
            Row::Lines.change(&mut o, true);
            Row::Experience.change(&mut o, true);
        }
        assert_eq!((o.volume, o.lines, o.experience), (0, 2160, 16));
        let mut menu = Menu::new(std::env::temp_dir(), o, true, true);
        menu.open(true);
        let (triangles, letters) = menu.draw([1920.0, 1080.0], 2.0);
        assert!(letters && !triangles.is_empty() && menu.places.len() == rows().count());
        // Nichts wird abgeschnitten, und nichts liegt daneben.
        let (triangles, _) = menu.draw([1920.0, 1200.0], 1.5);
        for part in &triangles {
            assert!(part.clip[2] >= 1919.0 && part.clip[3] >= 1199.0, "{:?}", part.clip);
            assert!(part.vertices.iter().all(|(at, ..)| at[0] <= 1922.0 && at[1] <= 1202.0));
        }
    }
}
