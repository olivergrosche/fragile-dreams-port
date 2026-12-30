//! The controls on a phone's touch screen, drawn over the finished picture: rings to put a
//! thumb on, with the game's own pictures of the Wii Remote's and Nunchuk's buttons in them.
//! What they do is `wii_input::touch`'s.

use egui::{Color32, Pos2, Rect, Stroke, pos2, vec2};
use wii_input::button;
use wii_input::touch::{Control, Held, Place};
use wii_look::prompts::Wii;
use wii_look::ui::theme::Theme;

/// The controls as they are to be shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub places: [Place; Control::COUNT],
    /// The game waits in a menu: only what that takes shows.
    pub menu: bool,
    /// What the fingers on them hold.
    pub held: Held,
    /// How well they are seen, 0 to 1.
    pub opacity: f32,
    /// The screen's size in points, and its pixels to each.
    pub size: [f32; 2],
    pub pixels_per_point: f32,
}

/// The game's picture of a control. The settings menu's is the Home button's, whose place on the
/// console it has.
fn picture(control: Control) -> char {
    match control {
        Control::Stick => Wii::Stick.glyph(),
        Control::Cross => Wii::Dpad.glyph(),
        Control::A => Wii::A.glyph(),
        Control::B => Wii::B.glyph(),
        Control::Z => Wii::Z.glyph(),
        Control::C => Wii::C.glyph(),
        Control::Spin => Wii::Remote.glyph(),
        Control::Plus => Wii::Plus.glyph(),
        Control::Minus => Wii::Minus.glyph(),
        Control::Menu => HOME,
    }
}

/// The Home button in the game's picture font (which its text does not use: see
/// [`Wii::SecondB`]).
const HOME: char = 'F';

/// What is written on a control where there is no picture of it.
fn word(control: Control) -> &'static str {
    match control {
        Control::Stick => "",
        Control::Menu => "",
        Control::Cross => "",
        Control::A => "A",
        Control::B => "B",
        Control::Z => "Z",
        Control::C => "C",
        Control::Spin => wii_input::touch::spin_word(),
        Control::Plus => "+",
        Control::Minus => "−",
    }
}

/// White, seen `alpha` well.
fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Bars at the top of a picture `size` points big, each taller than the one before it, the
/// first `lit` of them bright.
pub fn draw_bars(ctx: &egui::Context, size: [f32; 2], lit: u32) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let unit = size[1] / 100.0;
    let count = crate::pause::BARS;
    let left = size[0] / 2.0 - (count as f32 * 1.6 - 0.6) * unit / 2.0;
    for bar in 0..count {
        let tall = (1.6 + bar as f32 * 0.8) * unit;
        let place = Rect::from_min_size(pos2(left + bar as f32 * 1.6 * unit, 8.0 * unit - tall), vec2(unit, tall));
        painter.rect_filled(place.expand(0.2 * unit), 0.3 * unit, Color32::from_black_alpha(110));
        painter.rect_filled(place, 0.2 * unit, white(if bar < lit { 0.95 } else { 0.18 }));
    }
}

pub fn draw(ctx: &egui::Context, theme: Option<&Theme>, shown: &Shown) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let opacity = shown.opacity.clamp(0.0, 1.0);
    let ring = |at: Pos2, radius: f32, held: bool| {
        // Dark under a light rim, to be seen over snow as over space; lit while it is held.
        let fill = if held { white(0.45 * opacity) } else { Color32::from_black_alpha((0.4 * opacity * 255.0) as u8) };
        painter.circle_filled(at, radius, fill);
        painter.circle_stroke(at, radius - 1.0, Stroke::new(if held { 2.5_f32 } else { 1.75 }, white(if held { opacity } else { 0.75 * opacity })));
    };
    for place in shown.places.iter().filter(|place| (!shown.menu || place.control.in_menus()) && wii_input::touch::has(place.control)) {
        let (at, radius) = (pos2(place.centre[0], place.centre[1]), place.radius);
        let icon = |at: Pos2, height: f32| {
            let Some(theme) = theme else {
                // A game that brings no pictures of the buttons: what is written on them.
                if place.control == Control::Menu {
                    // Three bars, drawn: the font has no such letter.
                    for row in [-1.0, 0.0, 1.0] {
                        let middle = at + vec2(0.0, row * height * 0.24);
                        painter.line_segment([middle - vec2(height * 0.34, 0.0), middle + vec2(height * 0.34, 0.0)], Stroke::new(height * 0.08, white(0.35 + 0.65 * opacity)));
                    }
                    return;
                }
                let word = word(place.control);
                let size = height * if word.chars().count() > 1 { 0.42 } else { 0.8 };
                painter.text(at, egui::Align2::CENTER_CENTER, word, egui::FontId::proportional(size), white(0.35 + 0.65 * opacity));
                return;
            };
            let _ = theme.icon(&painter, picture(place.control), Rect::from_center_size(at, vec2(height, height)), white(0.35 + 0.65 * opacity));
        };
        match place.control {
            Control::Stick => {
                let [x, y] = shown.held.stick;
                let pushed = x != 0.0 || y != 0.0;
                ring(at, radius, false);
                let knob = at + vec2(x, -y) * radius * 0.55;
                ring(knob, radius * 0.45, pushed);
                icon(knob, radius * 0.62);
            }
            Control::Cross => {
                ring(at, radius, false);
                icon(at, radius * 1.25);
                if theme.is_none() {
                    let color = white(0.35 + 0.65 * opacity);
                    let ways = [vec2(0.0, -1.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(1.0, 0.0)];
                    for (way, word) in ways.into_iter().zip(wii_input::touch::cross_words()) {
                        let (tip, side) = (at + way * radius * 0.9, vec2(way.y, way.x) * radius * 0.13);
                        let back = tip - way * radius * 0.16;
                        painter.add(egui::Shape::convex_polygon(vec![tip, back + side, back - side], color, Stroke::NONE));
                        painter.text(at + way * vec2(radius * 0.4, radius * 0.55), egui::Align2::CENTER_CENTER, word, egui::FontId::proportional(radius * 0.23), color);
                    }
                }
                for (arm, way) in [(button::UP, vec2(0.0, -1.0)), (button::DOWN, vec2(0.0, 1.0)), (button::LEFT, vec2(-1.0, 0.0)), (button::RIGHT, vec2(1.0, 0.0))] {
                    if shown.held.buttons & arm != 0 {
                        painter.circle_filled(at + way * radius * 0.72, radius * 0.24, white(0.9 * opacity));
                    }
                }
            }
            control => {
                let held = shown.held.buttons & control.button() != 0 || control == Control::Spin && shown.held.shake;
                ring(at, radius, held);
                icon(at, radius * if control == Control::Spin { 1.4 } else { 1.15 });
            }
        }
    }
}
