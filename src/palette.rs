//! Dystopia's colours, and how a cell's colour is resolved against them.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

pub const fn hex(v: u32) -> Rgb {
    Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 }
}

pub const PHOSPHOR: Rgb = hex(0x00c437);
pub const PHOSPHOR_HI: Rgb = hex(0x58ff80);
pub const PHOSPHOR_LO: Rgb = hex(0x145c2a);
pub const INK: Rgb = hex(0xe3e7df);
pub const DIM: Rgb = hex(0xa9b3a6);
pub const FAINT: Rgb = hex(0x8a9483);
pub const HAZARD: Rgb = hex(0xc8a000);
/// The one colour on this machine that means STOP.
pub const ALARM: Rgb = hex(0xe0261b);
pub const LAMP: Rgb = hex(0xf0a640);
pub const GLASS: Rgb = hex(0x07090a);
pub const BLACK: Rgb = hex(0x040505);
pub const EDGE: Rgb = hex(0x343a3e);
pub const STEEL: Rgb = hex(0x1b1e21);

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub ansi: [Rgb; 16],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            foreground: hex(0xb9f5c9),
            background: GLASS,
            cursor: PHOSPHOR_HI,
            selection: PHOSPHOR_LO,
            ansi: [
                hex(0x1b1e21),
                ALARM,
                PHOSPHOR,
                HAZARD,
                hex(0x4f8fc0),
                hex(0xa877b8),
                hex(0x3fb3c4),
                DIM,
                hex(0x667076),
                hex(0xff6f5e),
                PHOSPHOR_HI,
                LAMP,
                hex(0x7db8e8),
                hex(0xd39be0),
                hex(0x5fd6e6),
                INK,
            ],
        }
    }
}

impl Palette {
    /// `overrides` are colours a program has set with OSC 4/10/11/12.
    pub fn resolve(&self, color: Color, overrides: &Colors) -> Rgb {
        match color {
            Color::Spec(rgb) => rgb,
            Color::Indexed(i) => overrides[i as usize].unwrap_or_else(|| self.index(i as usize)),
            Color::Named(n) => overrides[n].unwrap_or_else(|| self.index(n as usize)),
        }
    }

    /// Any slot of the terminal's colour table, including the named extras.
    pub fn index(&self, i: usize) -> Rgb {
        const FG: usize = NamedColor::Foreground as usize;
        const BG: usize = NamedColor::Background as usize;
        const CURSOR: usize = NamedColor::Cursor as usize;
        const DIM_FIRST: usize = NamedColor::DimBlack as usize;
        const DIM_LAST: usize = NamedColor::DimWhite as usize;
        const BRIGHT_FG: usize = NamedColor::BrightForeground as usize;
        const DIM_FG: usize = NamedColor::DimForeground as usize;
        match i {
            0..=15 => self.ansi[i],
            16..=231 => {
                let i = i - 16;
                let step = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
                Rgb { r: step(i / 36), g: step(i / 6 % 6), b: step(i % 6) }
            }
            232..=255 => {
                let v = (8 + (i - 232) * 10) as u8;
                Rgb { r: v, g: v, b: v }
            }
            BG => self.background,
            CURSOR => self.cursor,
            DIM_FIRST..=DIM_LAST => dim(self.ansi[i - DIM_FIRST]),
            BRIGHT_FG => self.foreground,
            DIM_FG => dim(self.foreground),
            FG => self.foreground,
            _ => self.foreground,
        }
    }
}

pub fn dim(c: Rgb) -> Rgb {
    scale(c, 0.62)
}

pub fn scale(c: Rgb, by: f32) -> Rgb {
    let f = |v: u8| (v as f32 * by).round().clamp(0.0, 255.0) as u8;
    Rgb { r: f(c.r), g: f(c.g), b: f(c.b) }
}

/// WCAG contrast ratio, used to keep text readable against its ground.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let lum = |c: Rgb| {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let (a, b) = (lum(a) + 0.05, lum(b) + 0.05);
    if a > b { a / b } else { b / a }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ink_is_readable_on_the_glass() {
        let p = Palette::default();
        assert!(contrast(p.foreground, p.background) > 12.0);
        for (i, c) in p.ansi.iter().enumerate().skip(1) {
            let floor = if i == 8 || i == 1 { 3.0 } else { 4.5 };
            let got = contrast(*c, p.background);
            assert!(got >= floor, "ansi {i} is {got:.2}:1");
        }
    }

    #[test]
    fn colour_cube_corners() {
        let p = Palette::default();
        assert_eq!(p.index(16), hex(0x000000));
        assert_eq!(p.index(231), hex(0xffffff));
        assert_eq!(p.index(196), hex(0xff0000));
        assert_eq!(p.index(232), hex(0x080808));
        assert_eq!(p.index(255), hex(0xeeeeee));
    }

    #[test]
    fn programs_can_override() {
        let p = Palette::default();
        let mut o = Colors::default();
        o[1] = Some(hex(0x123456));
        assert_eq!(p.resolve(Color::Indexed(1), &o), hex(0x123456));
        assert_eq!(p.resolve(Color::Named(NamedColor::Red), &o), hex(0x123456));
        assert_eq!(p.resolve(Color::Indexed(2), &o), PHOSPHOR);
    }
}
