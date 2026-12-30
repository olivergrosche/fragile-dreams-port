//! A phone's touch screen: which finger is on which of the controls over the picture, or on the
//! picture itself, and what the game is told of it. (The settings menu hears fingers as the
//! mouse they also are.)

use super::{CURSOR, MENU_SHOWN, SCREEN, Screen, picture_point};
use crate::touch_controls::Shown;
use wii_input::touch::{Control, Said, Touch, layout};
use wii_settings::InputSettings;
use std::cell::RefCell;
use std::time::Instant;

/// What a finger did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) enum Did {
    Land,
    Move,
    Lift,
    /// The system took it away.
    Cancel,
}

struct Fingers {
    touch: Touch,
    start: Instant,
    script: Vec<Scripted>,
}

thread_local! {
    static FINGERS: RefCell<Fingers> = RefCell::new(Fingers {
        touch: Touch::default(),
        start: Instant::now(),
        script: std::env::var("WII_TOUCH").map(|text| script(&text)).unwrap_or_default(),
    });
}

/// The finger `id` did something at `at`, in the window's pixels. Returns whether that opens the
/// settings menu.
pub(super) fn finger(id: u64, did: Did, at: [f32; 2]) -> bool {
    let Some(screen) = SCREEN.with(|s| s.get()) else { return false };
    let point = at.map(|v| v / screen.scale);
    let in_menu = MENU_SHOWN.with(|m| m.get());
    let said = FINGERS.with(|f| {
        let Fingers { touch, start, .. } = &mut *f.borrow_mut();
        let now = start.elapsed().as_secs_f64();
        let said = match did {
            // The settings menu's own, for as long as it stays down.
            Did::Land if in_menu => Said::Nothing,
            Did::Land => touch.down(id, point, now),
            Did::Move => touch.moved(id, point),
            Did::Lift if !in_menu => touch.up(id, point, now, wii_input::menu_pick()),
            Did::Lift | Did::Cancel => {
                touch.canceled(id);
                Said::Nothing
            }
        };
        wii_input::touch_held(touch.held());
        said
    });
    match said {
        Said::Nothing | Said::Menu => {}
        Said::Land(p) => wii_input::touch_lands(on_picture(p, screen)),
        Said::Drag(p) => wii_input::touch_drags(on_picture(p, screen)),
        Said::Tap => wii_input::touch_taps(),
        Said::TapAt(p) => {
            wii_input::touch_lands(on_picture(p, screen));
            wii_input::touch_taps();
        }
    }
    said == Said::Menu
}

/// The place on the game's picture of a point on the screen.
fn on_picture(p: [f32; 2], screen: Screen) -> [f32; 2] {
    let [x, y] = p.map(|v| (v * screen.scale).floor() as i32);
    let at = picture_point(screen.pixels, x, y);
    CURSOR.with(|c| c.set(Some(at)));
    at
}

/// The window is no longer the one in use: no finger on the screen is for it.
pub(super) fn clear() {
    FINGERS.with(|f| f.borrow_mut().touch.clear());
}

/// Puts the controls where they belong now, and says how they look; `None` while there are none.
pub(super) fn show(input: &InputSettings, menu_open: bool) -> Option<Shown> {
    let screen = SCREEN.with(|s| s.get())?;
    play_script(screen);
    let (size, insets) = (screen.size(), screen.insets());
    wii_input::touch::set_width(size[0]);
    let (wanted, menu) = (wii_input::touch_wanted(), wii_input::menu_pick());
    let places = (wanted && !menu_open).then(|| layout(size, insets, input.touch_size));
    let held = FINGERS.with(|f| {
        let touch = &mut f.borrow_mut().touch;
        touch.set(places, menu);
        touch.held()
    });
    wii_input::touch_held(held);
    // (Under the settings menu the game's prompts stay as they were.)
    wii_input::touch_shown(wanted);
    places.map(|places| Shown { places, menu, held, opacity: input.touch_opacity, size, pixels_per_point: screen.scale })
}

// ---------------------------------------------------------------------------------------------
// Scripted fingers
// ---------------------------------------------------------------------------------------------

/// Development aid, `WII_TOUCH=<from>-<to>:<where>,...`: fingers on the screen of `WII_PHONE`, to
/// try the controls without one. The times are seconds since the window opened; `<where>` is a
/// control (`stick`, `cross`, `a`, `b`, `z`, `c`, `spin`, `plus`, `minus`, `menu`), with
/// `@<x>/<y>` so many of its radii beside its middle (`stick@0/1` pushes it up), or
/// `picture@<x>/<y>` a place on the screen, 0 to 1 across and down it. (`menu` opens nothing here:
/// `WII_MENU_TOGGLE` does.)
#[derive(Clone, Debug, PartialEq)]
struct Scripted {
    from: f64,
    to: f64,
    /// `None` for a place on the picture.
    on: Option<Control>,
    at: [f32; 2],
    /// Where it is drawn to meanwhile (`picture@0.6/0.5>0.8/0.5`).
    to_place: Option<[f32; 2]>,
    down: bool,
}

fn script(text: &str) -> Vec<Scripted> {
    let read = |entry: &str| -> Option<Scripted> {
        let (times, place) = entry.split_once(':')?;
        let (from, to) = times.split_once('-')?;
        let (name, at) = place.split_once('@').unwrap_or((place, "0/0"));
        let pair = |text: &str| -> Option<[f32; 2]> {
            let (x, y) = text.split_once('/')?;
            Some([x.parse().ok()?, y.parse().ok()?])
        };
        let (at, to_place) = at.split_once('>').map_or((at, None), |(at, end)| (at, Some(end)));
        let on = match name {
            "stick" => Some(Control::Stick),
            "cross" => Some(Control::Cross),
            "a" => Some(Control::A),
            "b" => Some(Control::B),
            "z" => Some(Control::Z),
            "c" => Some(Control::C),
            "spin" => Some(Control::Spin),
            "plus" => Some(Control::Plus),
            "minus" => Some(Control::Minus),
            "menu" => Some(Control::Menu),
            "picture" => None,
            _ => return None,
        };
        Some(Scripted { from: from.parse().ok()?, to: to.parse().ok()?, on, at: pair(at)?, to_place: match to_place { Some(end) => Some(pair(end)?), None => None }, down: false })
    };
    let entries = text.split(',').map(str::trim).filter(|entry| !entry.is_empty());
    entries
        .filter_map(|entry| {
            let scripted = read(entry);
            if scripted.is_none() {
                eprintln!("[window] WII_TOUCH: `{entry}` is not <from>-<to>:<control or picture>[@<x>/<y>]");
            }
            scripted
        })
        .collect()
}

fn play_script(screen: Screen) {
    let due: Vec<(u64, Did, [f32; 2])> = FINGERS.with(|f| {
        let Fingers { touch, start, script } = &mut *f.borrow_mut();
        let now = start.elapsed().as_secs_f64();
        let place = |scripted: &Scripted| {
            let part = ((now - scripted.from) / (scripted.to - scripted.from)).clamp(0.0, 1.0) as f32;
            let end = scripted.to_place.unwrap_or(scripted.at);
            let at = [0, 1].map(|i| scripted.at[i] + (end[i] - scripted.at[i]) * part);
            match scripted.on {
                Some(control) => {
                    let place = touch.place(control)?;
                    Some([place.centre[0] + at[0] * place.radius, place.centre[1] - at[1] * place.radius])
                }
                None => Some([at[0] * screen.size()[0], at[1] * screen.size()[1]]),
            }
        };
        let mut due = Vec::new();
        for (id, scripted) in (1_000_u64..).zip(script.iter_mut()) {
            let did = match scripted.down {
                false if (scripted.from..scripted.to).contains(&now) => Did::Land,
                true if now >= scripted.to => Did::Lift,
                true if scripted.to_place.is_some() => Did::Move,
                _ => continue,
            };
            if let Some(at) = place(scripted) {
                scripted.down = did != Did::Lift;
                if did != Did::Move {
                    eprintln!("[window] WII_TOUCH: {did:?} {:?} at {now:.2} s", scripted.on);
                }
                due.push((id, did, at.map(|v| v * screen.scale)));
            }
        }
        due
    });
    for (id, did, at) in due {
        finger(id, did, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_of_fingers_is_read() {
        let read = script("1-2.5:stick@0/1, 3-3.1:a,4-5:picture@0.5/0.25,oops,6-7:nose");
        assert_eq!(
            read,
            [
                Scripted { from: 1.0, to: 2.5, on: Some(Control::Stick), at: [0.0, 1.0], to_place: None, down: false },
                Scripted { from: 3.0, to: 3.1, on: Some(Control::A), at: [0.0, 0.0], to_place: None, down: false },
                Scripted { from: 4.0, to: 5.0, on: None, at: [0.5, 0.25], to_place: None, down: false },
            ]
        );
    }
}
