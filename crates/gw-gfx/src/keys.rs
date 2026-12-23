//! A window's keys as those of a PC.

use gw_core::terminal::Key;
use winit::event::KeyEvent;
use winit::keyboard::{Key as Named, KeyCode, ModifiersState, NamedKey, PhysicalKey};

pub fn keys(event: &KeyEvent, held: ModifiersState) -> Vec<Key> {
    if held.super_key() {
        return Vec::new();
    }
    if let Named::Named(name) = &event.logical_key {
        if let Some(k) = named(*name, held) {
            return vec![k];
        }
    }
    let code = match event.physical_key {
        PhysicalKey::Code(c) => Some(c),
        PhysicalKey::Unidentified(_) => None,
    };
    if held.control_key() || held.alt_key() {
        return code.and_then(|c| with(c, held)).into_iter().collect();
    }
    let text = event.text.as_deref().unwrap_or_default();
    text.chars()
        .filter_map(gw_core::cp437::byte)
        .map(Key::Char)
        .collect()
}

fn named(name: NamedKey, held: ModifiersState) -> Option<Key> {
    let ctrl = held.control_key();
    let either = |plain, with_ctrl| Key::Scan(if ctrl { with_ctrl } else { plain });
    Some(match name {
        NamedKey::Enter => Key::Char(13),
        NamedKey::Tab if held.shift_key() => Key::Scan(15),
        NamedKey::Tab => Key::Char(9),
        NamedKey::Backspace => Key::Char(8),
        NamedKey::Escape => Key::Char(27),
        NamedKey::Home => either(71, 119),
        NamedKey::ArrowUp => Key::Scan(72),
        NamedKey::PageUp => either(73, 132),
        NamedKey::ArrowLeft => either(75, 115),
        NamedKey::ArrowRight => either(77, 116),
        NamedKey::End => either(79, 117),
        NamedKey::ArrowDown => Key::Scan(80),
        NamedKey::PageDown => either(81, 118),
        NamedKey::Insert => Key::Scan(82),
        NamedKey::Delete => Key::Scan(83),
        NamedKey::Pause => Key::Break,
        _ => {
            let n = [
                NamedKey::F1,
                NamedKey::F2,
                NamedKey::F3,
                NamedKey::F4,
                NamedKey::F5,
                NamedKey::F6,
                NamedKey::F7,
                NamedKey::F8,
                NamedKey::F9,
                NamedKey::F10,
            ]
            .iter()
            .position(|k| *k == name)? as u8;
            let first = if held.shift_key() {
                84
            } else if ctrl {
                94
            } else if held.alt_key() {
                104
            } else {
                59
            };
            Key::Scan(first + n)
        }
    })
}

/// Ctrl or Alt with a key, by where the key is.
fn with(code: KeyCode, held: ModifiersState) -> Option<Key> {
    use KeyCode::*;
    let rows: [(u8, &[KeyCode]); 4] = [
        (
            16,
            &[KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY, KeyU, KeyI, KeyO, KeyP],
        ),
        (30, &[KeyA, KeyS, KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL]),
        (44, &[KeyZ, KeyX, KeyC, KeyV, KeyB, KeyN, KeyM]),
        (
            120,
            &[
                Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0,
            ],
        ),
    ];
    let scan = rows
        .iter()
        .find_map(|(first, row)| Some(first + row.iter().position(|c| *c == code)? as u8));
    if held.alt_key() {
        return scan.map(Key::Scan);
    }
    match (code, scan) {
        (KeyC, _) => Some(Key::Break),
        (BracketLeft, _) => Some(Key::Char(27)),
        (Backslash, _) => Some(Key::Char(28)),
        (BracketRight, _) => Some(Key::Char(29)),
        (Digit6, _) => Some(Key::Char(30)),
        (Minus, _) => Some(Key::Char(31)),
        (_, Some(s @ 16..=50)) => {
            let letters = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
            let row = usize::from(s >= 30) + usize::from(s >= 44);
            let c = letters[row].as_bytes()[usize::from(s - [16, 30, 44][row])];
            Some(Key::Char(c & 31))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_ctrl_and_alt() {
        let (ctrl, alt) = (ModifiersState::CONTROL, ModifiersState::ALT);
        assert_eq!(with(KeyCode::KeyC, ctrl), Some(Key::Break));
        assert_eq!(with(KeyCode::KeyE, ctrl), Some(Key::Char(5)));
        assert_eq!(with(KeyCode::KeyM, alt), Some(Key::Scan(50)));
        assert_eq!(with(KeyCode::Digit0, alt), Some(Key::Scan(129)));
        assert_eq!(
            named(NamedKey::F10, ModifiersState::empty()),
            Some(Key::Scan(68))
        );
        assert_eq!(named(NamedKey::ArrowLeft, ctrl), Some(Key::Scan(115)));
    }
}
