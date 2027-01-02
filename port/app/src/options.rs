//! Die Einstellungen des Komfort-Menüs, in `optionen.ini` im Datenordner.

use crate::{aim, keys, qol, sound};
use std::sync::atomic::Ordering::Relaxed;
use std::path::{Path, PathBuf};
use wii_settings::{InternalResolution, Settings, TextureFilter, Vsync};

pub const LINES: [u32; 4] = [720, 1080, 1440, 2160];
pub const EXPERIENCE: [u32; 5] = [1, 2, 4, 8, 16];

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Vor dem Spiel kommt das Startfenster (nur Windows).
    pub start_window: bool,
    pub full_screen: bool,
    pub lines: u32,
    /// Zwischenbilder: Der Schirm zeigt 60 (oder mehr) statt der 30 des Spiels (`wii_render::interpolate`).
    pub smooth: bool,
    pub volume: u32,
    pub camera_speed: u32,
    pub camera_invert: bool,
    pub camera_distance: u32,
    pub free_walk: bool,
    pub shooter: bool,
    /// Eine echte Wii-Fernbedienung: 0 aus, 1 mit der Sensorleiste unter, 2 über dem Bild.
    pub wii_remote: u32,
    /// Die Sprache des Spiels (siehe `words`): 0 wie das System.
    pub language: u32,
    /// Der Ordner der gewählten Übersetzung (siehe `mods`), sonst leer. Sie geht vor `language`.
    pub translation: String,
    /// Zielen durch Bewegen: 0 aus, 1 im Blick aus den Augen, 2 immer.
    pub gyro: u32,
    pub gyro_speed: u32,
    pub tempo: u32,
    /// So viele Punkte statt einem.
    pub experience: u32,
    pub search_help: bool,
    pub touch_size: u32,
    pub touch_opacity: u32,
    /// `--touch`: nicht gespeichert.
    pub always_touch: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            start_window: true,
            full_screen: true,
            lines: 1440,
            smooth: false,
            volume: 100,
            camera_speed: 100,
            camera_invert: false,
            camera_distance: 100,
            free_walk: false,
            shooter: false,
            wii_remote: 0,
            language: 0,
            translation: String::new(),
            gyro: 0,
            gyro_speed: 100,
            tempo: 1,
            experience: 1,
            search_help: false,
            touch_size: 100,
            touch_opacity: 40,
            always_touch: false,
        }
    }
}

macro_rules! fields {
    ($each:ident) => {
        $each!(language translation start_window full_screen lines smooth volume camera_speed camera_invert camera_distance free_walk shooter gyro gyro_speed wii_remote tempo experience search_help touch_size touch_opacity)
    };
}

pub fn file(data: &Path) -> PathBuf {
    data.join("optionen.ini")
}

impl Options {
    /// Was in der Datei fehlt oder nicht passt, bleibt, wie es von Haus aus ist.
    pub fn parse(text: &str) -> Options {
        let mut options = Options::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')).map(|(k, v)| (k.trim(), v.trim())) {
            macro_rules! read {
                ($($name:ident)*) => { match key { $(stringify!($name) => if let Some(v) = value.parse().ok() { options.$name = v },)* _ => {} } };
            }
            fields!(read);
        }
        let fits = |list: &[u32], value: u32, other: u32| if list.contains(&value) { value } else { other };
        options.lines = fits(&LINES, options.lines, 1440);
        options.experience = fits(&EXPERIENCE, options.experience, 1);
        options.volume = options.volume.min(100);
        options.camera_speed = options.camera_speed.clamp(30, 200);
        options.tempo = options.tempo.clamp(1, 2);
        options.wii_remote = options.wii_remote.min(2);
        options.language = fits(&[0, 1, 2, 3, 4], options.language, 0);
        options.gyro = options.gyro.min(2);
        options.gyro_speed = options.gyro_speed.clamp(30, 400);
        options.camera_distance = options.camera_distance.clamp(60, 160);
        options.touch_size = options.touch_size.clamp(60, 160);
        options.touch_opacity = options.touch_opacity.clamp(20, 100);
        options
    }

    pub fn read(data: &Path) -> Options {
        Options::parse(&std::fs::read_to_string(file(data)).unwrap_or_default())
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        macro_rules! write {
            ($($name:ident)*) => { $(text += &format!("{} = {}\n", stringify!($name), self.$name);)* };
        }
        fields!(write);
        text
    }

    pub fn save(&self, data: &Path) {
        if let Err(e) = std::fs::write(file(data), self.text()) {
            eprintln!("[menü] die Einstellungen ließen sich nicht speichern: {e}");
        }
    }

    /// Was das Spiel und den Ton angeht, gilt sofort.
    pub fn apply(&self, mute: bool) {
        sound::set_volume(if mute { 0.0 } else { self.volume as f32 / 100.0 });
        aim::CAMERA_SPEED.store(self.camera_speed, Relaxed);
        aim::CAMERA_INVERT.store(self.camera_invert, Relaxed);
        aim::GYRO.store(self.gyro, Relaxed);
        aim::GYRO_SPEED.store(self.gyro_speed, Relaxed);
        aim::CAMERA_DISTANCE.store(self.camera_distance, Relaxed);
        aim::FREE_WALK.store(self.free_walk, Relaxed);
        aim::SHOOTER.store(self.shooter, Relaxed);
        qol::EXPERIENCE.store(self.experience, Relaxed);
        qol::SEARCH_HELP.store(self.search_help, Relaxed);
        sound::set_speed(self.tempo);
        wii_hw::set_speed(self.tempo * wii_runtime::clock::NORMAL_SPEED);
    }

    /// Was davon Bild und Bedienung angeht, wie es die Basis kennt.
    pub fn settings(&self) -> Settings {
        let mut all = Settings::default();
        all.graphics.internal_resolution = match self.lines {
            720 => InternalResolution::P720,
            1080 => InternalResolution::P1080,
            2160 => InternalResolution::P2160,
            _ => InternalResolution::P1440,
        };
        all.graphics.anisotropy = 8;
        all.graphics.texture_filter = TextureFilter::Game;
        all.graphics.vsync = Vsync::On;
        all.graphics.frame_interpolation = self.smooth;
        // (Ein Tablet mit 120 Hz schaffte 76, ungleich und warm; 60 sind leicht.)
        if cfg!(target_os = "android") {
            (all.graphics.framerate_cap, all.graphics.framerate_custom) = (wii_settings::FramerateCap::Custom, 60);
        }
        (all.display.width, all.display.height) = (1600, 900);
        all.input = keys::settings();
        if self.wii_remote > 0 {
            all.input.wii_remote = true;
            // (Fest auf der Maus dürfte die Fernbedienung nicht zeigen.)
            all.input.pointer_source = wii_settings::PointerSource::Auto;
            all.input.sensor_bar = if self.wii_remote == 2 { wii_settings::SensorBar::Above } else { wii_settings::SensorBar::Below };
        }
        all.input.touch_size = self.touch_size as f32 / 100.0;
        all.input.touch_opacity = self.touch_opacity as f32 / 100.0;
        if self.always_touch {
            all.input.touch_controls = wii_settings::TouchControls::On;
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_again_and_nonsense_is_not() {
        let options = Options { tempo: 2, free_walk: true, wii_remote: 2, translation: "Fragile ESP".into(), experience: 8, volume: 30, ..Options::default() };
        assert_eq!(Options::parse(&options.text()), options);
        assert_eq!(Options::parse("tempo = 0\nexperience = 3\nlines = x\nvolume=900\n???"), Options::default());
    }
}
