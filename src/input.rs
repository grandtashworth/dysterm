//! Turning key presses and pasted text into the bytes a program expects.

use alacritty_terminal::term::TermMode;
use winit::keyboard::{Key, ModifiersState, NamedKey};

/// xterm's modifier parameter: 1 plus a bit for each key held.
fn modifier_code(mods: ModifiersState) -> u8 {
    1 + mods.shift_key() as u8 + 2 * mods.alt_key() as u8 + 4 * mods.control_key() as u8
}

/// The bytes for a key press, or `None` if it sends nothing (a bare Shift, say).
///
/// `text` is what the keyboard layout produced for the key.
pub fn encode(key: &Key, text: Option<&str>, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    match key {
        Key::Named(named) => encode_named(*named, mods, mode),
        Key::Character(c) => encode_text(text.unwrap_or(c), c, mods),
        // A dead key that has just completed arrives as text alone.
        _ => text.filter(|t| !t.is_empty()).map(|t| t.as_bytes().to_vec()),
    }
}

fn encode_text(text: &str, key: &str, mods: ModifiersState) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    if mods.alt_key() {
        out.push(0x1b);
    }
    if mods.control_key() {
        if let Some(b) = key.chars().next().and_then(control_byte) {
            out.push(b);
            return Some(out);
        }
    }
    // With Ctrl held some layouts report an empty string; fall back to the key.
    let text = if text.is_empty() { key } else { text };
    out.extend_from_slice(text.as_bytes());
    Some(out)
}

fn control_byte(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as u8 - b'a' + 1,
        ' ' | '@' | '2' => 0x00,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '/' | '-' | '7' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    })
}

fn encode_named(key: NamedKey, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    let code = modifier_code(mods);
    let plain = code == 1;

    // ESC [ A, or ESC O A in application cursor mode, or ESC [ 1 ; mod A.
    let cursor = |letter: char| {
        Some(if !plain {
            format!("\x1b[1;{code}{letter}").into_bytes()
        } else if mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{letter}").into_bytes()
        } else {
            format!("\x1b[{letter}").into_bytes()
        })
    };
    let tilde = |n: u8| Some(if plain { format!("\x1b[{n}~") } else { format!("\x1b[{n};{code}~") }.into_bytes());
    let function = |letter: char| {
        Some(if plain { format!("\x1bO{letter}") } else { format!("\x1b[1;{code}{letter}") }.into_bytes())
    };
    let simple = |byte: u8| Some(if mods.alt_key() { vec![0x1b, byte] } else { vec![byte] });

    match key {
        NamedKey::ArrowUp => cursor('A'),
        NamedKey::ArrowDown => cursor('B'),
        NamedKey::ArrowRight => cursor('C'),
        NamedKey::ArrowLeft => cursor('D'),
        NamedKey::Home => cursor('H'),
        NamedKey::End => cursor('F'),
        NamedKey::Insert => tilde(2),
        NamedKey::Delete => tilde(3),
        NamedKey::PageUp => tilde(5),
        NamedKey::PageDown => tilde(6),
        NamedKey::F1 => function('P'),
        NamedKey::F2 => function('Q'),
        NamedKey::F3 => function('R'),
        NamedKey::F4 => function('S'),
        NamedKey::F5 => tilde(15),
        NamedKey::F6 => tilde(17),
        NamedKey::F7 => tilde(18),
        NamedKey::F8 => tilde(19),
        NamedKey::F9 => tilde(20),
        NamedKey::F10 => tilde(21),
        NamedKey::F11 => tilde(23),
        NamedKey::F12 => tilde(24),
        NamedKey::Enter => simple(b'\r'),
        NamedKey::Escape => simple(0x1b),
        NamedKey::Backspace => simple(if mods.control_key() { 0x08 } else { 0x7f }),
        NamedKey::Tab if mods.shift_key() => Some(b"\x1b[Z".to_vec()),
        NamedKey::Tab => simple(b'\t'),
        NamedKey::Space if mods.control_key() => simple(0x00),
        NamedKey::Space => simple(b' '),
        _ => None,
    }
}

/// Prepare pasted text for the program.
///
/// Escape characters are removed, so a clipboard cannot end a bracketed paste
/// early and have the rest typed as commands.
pub fn paste(text: &str, mode: TermMode) -> Vec<u8> {
    let clean: String = text.chars().filter(|c| *c != '\x1b' && *c != '\u{9b}').collect();
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        clean.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: ModifiersState = ModifiersState::empty();

    fn named(k: NamedKey, mods: ModifiersState, mode: TermMode) -> String {
        String::from_utf8(encode(&Key::Named(k), None, mods, mode).unwrap()).unwrap()
    }

    fn typed(c: &str, mods: ModifiersState) -> Vec<u8> {
        encode(&Key::Character(c.into()), Some(c), mods, TermMode::NONE).unwrap()
    }

    #[test]
    fn arrows_follow_cursor_mode() {
        assert_eq!(named(NamedKey::ArrowUp, NONE, TermMode::NONE), "\x1b[A");
        assert_eq!(named(NamedKey::ArrowUp, NONE, TermMode::APP_CURSOR), "\x1bOA");
        // Modified arrows look the same in both modes.
        assert_eq!(named(NamedKey::ArrowRight, ModifiersState::CONTROL, TermMode::APP_CURSOR), "\x1b[1;5C");
        assert_eq!(
            named(NamedKey::ArrowLeft, ModifiersState::SHIFT | ModifiersState::ALT, TermMode::NONE),
            "\x1b[1;4D"
        );
    }

    #[test]
    fn editing_and_function_keys() {
        assert_eq!(named(NamedKey::Delete, NONE, TermMode::NONE), "\x1b[3~");
        assert_eq!(named(NamedKey::PageUp, ModifiersState::CONTROL, TermMode::NONE), "\x1b[5;5~");
        assert_eq!(named(NamedKey::F1, NONE, TermMode::NONE), "\x1bOP");
        assert_eq!(named(NamedKey::F5, NONE, TermMode::NONE), "\x1b[15~");
        assert_eq!(named(NamedKey::F12, ModifiersState::SHIFT, TermMode::NONE), "\x1b[24;2~");
        assert_eq!(named(NamedKey::Tab, ModifiersState::SHIFT, TermMode::NONE), "\x1b[Z");
        assert_eq!(named(NamedKey::Backspace, NONE, TermMode::NONE), "\x7f");
    }

    #[test]
    fn control_and_alt() {
        assert_eq!(typed("c", ModifiersState::CONTROL), b"\x03");
        assert_eq!(typed("C", ModifiersState::CONTROL | ModifiersState::SHIFT), b"\x03");
        assert_eq!(typed("[", ModifiersState::CONTROL), b"\x1b");
        assert_eq!(typed("x", ModifiersState::ALT), b"\x1bx");
        assert_eq!(typed("a", ModifiersState::CONTROL | ModifiersState::ALT), b"\x1b\x01");
        assert_eq!(typed("ž", NONE), "ž".as_bytes());
    }

    #[test]
    fn bare_modifiers_send_nothing() {
        assert_eq!(encode(&Key::Named(NamedKey::Shift), None, ModifiersState::SHIFT, TermMode::NONE), None);
    }

    #[test]
    fn paste_cannot_break_out_of_its_brackets() {
        let evil = "safe\x1b[201~rm -rf /\n";
        let got = String::from_utf8(paste(evil, TermMode::BRACKETED_PASTE)).unwrap();
        assert_eq!(got, "\x1b[200~safe[201~rm -rf /\n\x1b[201~");
        assert_eq!(paste("a\r\nb\nc", TermMode::NONE), b"a\rb\rc");
    }
}
