//! Belegung für Fragile Dreams. Jedes Gerät hat alles: A greift an und spricht an, B (halten) blickt aus den Augen, Z holt die
//! Kamera hinter die Figur, C duckt sich, das Steuerkreuz öffnet Tasche, Karte, Waffen und „Über mich“, + hält an.
//! „Schütteln“ heißt hier: die Fernbedienung ans Ohr halten, dann spricht der Begleiter (`remote.rs`).
//! Der rechte Stick gehört `aim.rs`.

use wii_settings::{Action as Act, Bound, GamepadBind as Pad, InputBind::{Key as K, Mouse as M}, InputSettings, Key, MouseButton, PadButton, PointerSource, Slot::{self, Alt, Main}};

pub fn settings() -> InputSettings {
    let mut input = InputSettings { pointer_source: PointerSource::Mouse, motion_pointer: false, touchpad_pointer: false, motion_shake: false, motion_tilt: false, ..InputSettings::as_in_the_readme() };
    let pad: [(Act, Slot, Option<PadButton>); 8] = [
        (Act::Minus, Main, Some(PadButton::Select)),
        (Act::Z, Main, Some(PadButton::LeftTrigger2)),
        (Act::Z, Alt, Some(PadButton::RightThumb)),
        (Act::C, Main, Some(PadButton::LeftTrigger)),
        (Act::C, Alt, Some(PadButton::West)),
        (Act::Shake, Main, Some(PadButton::North)),
        (Act::Shake, Alt, None),
        (Act::B, Alt, Some(PadButton::East)),
    ];
    for (action, slot, button) in pad {
        input.gamepad.set_slot(action, slot, button.map(Pad::Button));
    }
    // (Erst alles frei: Eine Taste darf nur eins tun.)
    for action in Act::ALL {
        input.keyboard.set_slot(action, Main, None);
        input.keyboard.set_slot(action, Alt, None);
    }
    for (action, main, alt) in [
        (Act::StickUp, K(Key::KeyW), None),
        (Act::StickDown, K(Key::KeyS), None),
        (Act::StickLeft, K(Key::KeyA), None),
        (Act::StickRight, K(Key::KeyD), None),
        (Act::A, M(MouseButton::Left), Some(K(Key::Space))),
        (Act::B, M(MouseButton::Right), Some(K(Key::Backspace))),
        (Act::Z, K(Key::KeyQ), Some(M(MouseButton::Middle))),
        (Act::C, K(Key::KeyC), Some(K(Key::ControlLeft))),
        (Act::Plus, K(Key::Escape), Some(K(Key::Enter))),
        (Act::Minus, K(Key::KeyN), None),
        (Act::DpadUp, K(Key::KeyI), Some(K(Key::ArrowUp))),
        (Act::DpadDown, K(Key::Tab), Some(K(Key::ArrowDown))),
        (Act::DpadLeft, K(Key::KeyM), Some(K(Key::ArrowLeft))),
        (Act::DpadRight, K(Key::KeyF), Some(K(Key::ArrowRight))),
        (Act::One, K(Key::Digit1), None),
        (Act::Two, K(Key::Digit2), None),
        (Act::Shake, K(Key::KeyE), None),
    ] {
        input.keyboard.set_slot(action, Main, Some(main));
        input.keyboard.set_slot(action, Alt, alt);
    }
    input.fast_forward_key = Bound(None);
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_device_has_every_button() {
        let input = settings();
        for action in Act::ALL {
            assert!(input.keyboard.both(action).iter().any(|bind| bind.is_some()), "Tastatur: {action:?}");
            if !matches!(action, Act::One | Act::Two) {
                assert!(input.gamepad.both(action).iter().any(|bind| bind.is_some()), "Pad: {action:?}");
            }
        }
    }
}
