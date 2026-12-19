//! Reporting the mouse to programs that ask for it.

use alacritty_terminal::term::TermMode;
use winit::keyboard::ModifiersState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    /// Movement with nothing held.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Press,
    Release,
    Move,
}

/// Whether the program wants to hear about this. Holding Shift always keeps the
/// mouse for the terminal, so text can be selected inside any program.
pub fn wanted(action: Action, button: Button, mods: ModifiersState, mode: TermMode) -> bool {
    if mods.shift_key() || !mode.intersects(TermMode::MOUSE_MODE) {
        return false;
    }
    match action {
        Action::Move if button == Button::None => mode.contains(TermMode::MOUSE_MOTION),
        Action::Move => mode.intersects(TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG),
        _ => true,
    }
}

/// Encode a report for a zero-based cell.
pub fn encode(
    action: Action,
    button: Button,
    (col, row): (usize, usize),
    mods: ModifiersState,
    mode: TermMode,
) -> Option<Vec<u8>> {
    let mut code = match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::None => 3,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    if action == Action::Move {
        code += 32;
    }
    code += 8 * mods.alt_key() as u8 + 16 * mods.control_key() as u8;

    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if action == Action::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{};{}{end}", col + 1, row + 1).into_bytes());
    }

    // The older form cannot say which button was released.
    if action == Action::Release {
        code = 3 | (code & !3);
    }
    let mut out = vec![0x1b, b'[', b'M', 32 + code];
    for v in [col, row] {
        let v = v as u32 + 33;
        if mode.contains(TermMode::UTF8_MOUSE) {
            // Two UTF-8 bytes at most, so 2047 is the last position it can say.
            let c = char::from_u32(v).filter(|_| v < 0x800)?;
            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        } else {
            out.push(u8::try_from(v).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: ModifiersState = ModifiersState::empty();

    #[test]
    fn sgr_reports() {
        let m = TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        assert_eq!(encode(Action::Press, Button::Left, (0, 0), NONE, m).unwrap(), b"\x1b[<0;1;1M");
        assert_eq!(encode(Action::Release, Button::Right, (9, 4), NONE, m).unwrap(), b"\x1b[<2;10;5m");
        assert_eq!(
            encode(Action::Press, Button::WheelDown, (300, 99), ModifiersState::CONTROL, m).unwrap(),
            b"\x1b[<81;301;100M"
        );
    }

    #[test]
    fn legacy_reports_stop_at_the_last_column_they_can_say() {
        let m = TermMode::MOUSE_REPORT_CLICK;
        assert_eq!(encode(Action::Press, Button::Left, (0, 0), NONE, m).unwrap(), b"\x1b[M !!");
        assert_eq!(encode(Action::Release, Button::Left, (0, 0), NONE, m).unwrap(), b"\x1b[M#!!");
        assert!(encode(Action::Press, Button::Left, (222, 0), NONE, m).is_some());
        assert!(encode(Action::Press, Button::Left, (223, 0), NONE, m).is_none());
    }

    #[test]
    fn shift_keeps_the_mouse() {
        let m = TermMode::MOUSE_MOTION;
        assert!(wanted(Action::Press, Button::Left, NONE, m));
        assert!(!wanted(Action::Press, Button::Left, ModifiersState::SHIFT, m));
        assert!(!wanted(Action::Press, Button::Left, NONE, TermMode::NONE));
        assert!(!wanted(Action::Move, Button::None, NONE, TermMode::MOUSE_DRAG));
        assert!(wanted(Action::Move, Button::Left, NONE, TermMode::MOUSE_DRAG));
    }
}
