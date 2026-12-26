//! Translation of the events of the `rdev` crate.
//!
//! Only the hook for Linux gets events from `rdev`, but this compiles on every
//! platform, so that it can be tested everywhere.

use crate::platform::keyboard_hook::{Key, KeyEvent, KeyEventType, ModifierKey, ModifierTracker};

/// Converts an rdev key to our internal Key representation.
pub(crate) fn rdev_key_to_key(rdev_key: &rdev::Key) -> Key {
    use rdev::Key as RK;
    match rdev_key {
        RK::Backspace => Key::Backspace,
        RK::Return => Key::Enter,
        RK::Tab => Key::Tab,
        RK::Escape => Key::Escape,
        RK::Space => Key::Space,
        RK::Delete => Key::Delete,
        RK::LeftArrow => Key::Left,
        RK::RightArrow => Key::Right,
        RK::UpArrow => Key::Up,
        RK::DownArrow => Key::Down,
        RK::Home => Key::Home,
        RK::End => Key::End,
        RK::PageUp => Key::PageUp,
        RK::PageDown => Key::PageDown,
        RK::F1 => Key::F(1),
        RK::F2 => Key::F(2),
        RK::F3 => Key::F(3),
        RK::F4 => Key::F(4),
        RK::F5 => Key::F(5),
        RK::F6 => Key::F(6),
        RK::F7 => Key::F(7),
        RK::F8 => Key::F(8),
        RK::F9 => Key::F(9),
        RK::F10 => Key::F(10),
        RK::F11 => Key::F(11),
        RK::F12 => Key::F(12),
        RK::KeyA => Key::Char('a'),
        RK::KeyB => Key::Char('b'),
        RK::KeyC => Key::Char('c'),
        RK::KeyD => Key::Char('d'),
        RK::KeyE => Key::Char('e'),
        RK::KeyF => Key::Char('f'),
        RK::KeyG => Key::Char('g'),
        RK::KeyH => Key::Char('h'),
        RK::KeyI => Key::Char('i'),
        RK::KeyJ => Key::Char('j'),
        RK::KeyK => Key::Char('k'),
        RK::KeyL => Key::Char('l'),
        RK::KeyM => Key::Char('m'),
        RK::KeyN => Key::Char('n'),
        RK::KeyO => Key::Char('o'),
        RK::KeyP => Key::Char('p'),
        RK::KeyQ => Key::Char('q'),
        RK::KeyR => Key::Char('r'),
        RK::KeyS => Key::Char('s'),
        RK::KeyT => Key::Char('t'),
        RK::KeyU => Key::Char('u'),
        RK::KeyV => Key::Char('v'),
        RK::KeyW => Key::Char('w'),
        RK::KeyX => Key::Char('x'),
        RK::KeyY => Key::Char('y'),
        RK::KeyZ => Key::Char('z'),
        RK::Num0 => Key::Char('0'),
        RK::Num1 => Key::Char('1'),
        RK::Num2 => Key::Char('2'),
        RK::Num3 => Key::Char('3'),
        RK::Num4 => Key::Char('4'),
        RK::Num5 => Key::Char('5'),
        RK::Num6 => Key::Char('6'),
        RK::Num7 => Key::Char('7'),
        RK::Num8 => Key::Char('8'),
        RK::Num9 => Key::Char('9'),
        other => Key::Other(format!("{:?}", other)),
    }
}

/// Translates an event for the engine. Returns `None` for events that do not
/// matter to it.
///
/// The `modifiers` have to see every event, whether the engine is interested or
/// not. Otherwise they miss the release of a key.
pub fn to_key_event(event: &rdev::EventType, modifiers: &ModifierTracker) -> Option<KeyEvent> {
    use rdev::EventType;
    let (key, event_type) = match event {
        EventType::KeyPress(key) => (key, KeyEventType::Press),
        EventType::KeyRelease(key) => (key, KeyEventType::Release),
        EventType::ButtonPress(_) => {
            let modifiers = modifiers.current();
            return Some(KeyEvent::new(
                Key::MouseButton,
                KeyEventType::Press,
                modifiers,
            ));
        }
        // Scrolling does not move the cursor.
        _ => return None,
    };
    let key = match key {
        // This key only selects other characters, unlike Alt.
        rdev::Key::AltGr => return None,
        key => match modifier_key(key) {
            Some(modifier) => {
                modifiers.set(modifier, event_type == KeyEventType::Press);
                // On its own, this key opens a launcher, which gets what is typed next.
                if modifier != ModifierKey::Meta {
                    return None;
                }
                Key::Other("Meta".into())
            }
            None => rdev_key_to_key(key),
        },
    };
    Some(KeyEvent::new(key, event_type, modifiers.current()))
}

fn modifier_key(key: &rdev::Key) -> Option<ModifierKey> {
    use rdev::Key as RK;
    match key {
        RK::ControlLeft | RK::ControlRight => Some(ModifierKey::Ctrl),
        RK::Alt => Some(ModifierKey::Alt),
        RK::ShiftLeft | RK::ShiftRight => Some(ModifierKey::Shift),
        RK::MetaLeft | RK::MetaRight => Some(ModifierKey::Meta),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rdev_key_mapping_chars() {
        assert_eq!(rdev_key_to_key(&rdev::Key::KeyA), Key::Char('a'));
        assert_eq!(rdev_key_to_key(&rdev::Key::Num5), Key::Char('5'));
    }

    #[test]
    fn test_rdev_key_mapping_special() {
        assert_eq!(rdev_key_to_key(&rdev::Key::Backspace), Key::Backspace);
        assert_eq!(rdev_key_to_key(&rdev::Key::Return), Key::Enter);
        assert_eq!(rdev_key_to_key(&rdev::Key::F1), Key::F(1));
    }

    use rdev::EventType::{ButtonPress, ButtonRelease, KeyPress, KeyRelease, MouseMove, Wheel};
    use rdev::{Button, Key as RK};

    /// Returns the keys that are pressed, with the modifiers in front of them.
    fn pressed(events: &[rdev::EventType]) -> Vec<String> {
        let modifiers = ModifierTracker::default();
        let events = events.iter().filter_map(|e| to_key_event(e, &modifiers));
        events
            .filter(|event| event.event_type == KeyEventType::Press)
            .map(|event| {
                let m = event.modifiers;
                let names = [
                    (m.ctrl, "Ctrl+"),
                    (m.alt, "Alt+"),
                    (m.shift, "Shift+"),
                    (m.meta, "Meta+"),
                ];
                let names = names.iter().filter(|(is_down, _)| *is_down);
                names.map(|(_, name)| *name).collect::<String>() + &event.key.to_string()
            })
            .collect()
    }

    #[test]
    fn test_modifiers_of_an_event() {
        let cases: [(&[rdev::EventType], &[&str]); 9] = [
            (&[KeyPress(RK::KeyA), KeyRelease(RK::KeyA)], &["a"]),
            (
                &[
                    KeyPress(RK::ControlLeft),
                    KeyPress(RK::KeyC),
                    KeyRelease(RK::KeyC),
                    KeyRelease(RK::ControlLeft),
                    KeyPress(RK::KeyV),
                ],
                &["Ctrl+c", "v"],
            ),
            (
                &[KeyPress(RK::ControlRight), KeyPress(RK::KeyC)],
                &["Ctrl+c"],
            ),
            (
                &[
                    KeyPress(RK::Alt),
                    KeyPress(RK::Tab),
                    KeyRelease(RK::Alt),
                    KeyPress(RK::KeyA),
                ],
                &["Alt+Tab", "a"],
            ),
            (&[KeyPress(RK::ShiftLeft), KeyPress(RK::KeyA)], &["Shift+a"]),
            (
                &[KeyPress(RK::ShiftRight), KeyPress(RK::KeyA)],
                &["Shift+a"],
            ),
            // This types characters on many keyboards.
            (&[KeyPress(RK::AltGr), KeyPress(RK::KeyE)], &["e"]),
            (&[KeyPress(RK::AltGr), KeyRelease(RK::AltGr)], &[]),
            // Both keys are down, and one of the releases is missing.
            (
                &[
                    KeyPress(RK::ControlLeft),
                    KeyPress(RK::ControlRight),
                    KeyRelease(RK::ControlRight),
                    KeyPress(RK::KeyA),
                ],
                &["a"],
            ),
        ];
        for (events, expected) in cases {
            assert_eq!(pressed(events), expected, "{events:?}");
        }
    }

    #[test]
    fn test_meta_key_is_reported_because_it_opens_a_launcher() {
        for key in [RK::MetaLeft, RK::MetaRight] {
            let events = [
                KeyPress(key),
                KeyPress(RK::KeyL),
                KeyRelease(key),
                KeyPress(RK::KeyA),
            ];
            assert_eq!(pressed(&events), ["Meta+Meta", "Meta+l", "a"]);
        }
    }

    #[test]
    fn test_mouse_buttons_are_reported_but_not_other_mouse_events() {
        let events = [
            MouseMove { x: 1.0, y: 1.0 },
            ButtonPress(Button::Left),
            ButtonRelease(Button::Left),
            Wheel {
                delta_x: 0,
                delta_y: 1,
            },
            ButtonPress(Button::Unknown(8)),
        ];
        assert_eq!(pressed(&events), ["MouseButton", "MouseButton"]);
    }

    #[test]
    fn test_release_of_a_key() {
        let event = to_key_event(&KeyRelease(RK::KeyA), &ModifierTracker::default()).unwrap();
        assert_eq!(
            (event.key, event.event_type),
            (Key::Char('a'), KeyEventType::Release)
        );
    }
}
