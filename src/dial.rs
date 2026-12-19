//! The one intensity dial, 1 to 10.
//!
//! The dial is not a volume knob on one effect. Every fault declares its value
//! at 1, 5 and 10, and the dial moves all of them together.

pub const MIN: u8 = 1;
pub const MAX: u8 = 10;
pub const DEFAULT: u8 = 4;

const NAMES: [&str; 10] = [
    "CLEAN SIGNAL",
    "MINOR DRIFT",
    "LINE NOISE",
    "FRAME TEAR",
    "PHOSPHOR BURN",
    "SECTOR LOSS",
    "CASCADE FAULT",
    "CONTAINMENT SLIP",
    "TOTAL CORRUPTION",
    "THE ORACLE ANSWERS ANYWAY",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Level(u8);

impl Default for Level {
    fn default() -> Self {
        Self(DEFAULT)
    }
}

impl Level {
    /// Out-of-range values are clamped, so a typo in a config file is not fatal.
    pub fn new(n: i64) -> Self {
        Self(n.clamp(MIN as i64, MAX as i64) as u8)
    }

    pub fn get(self) -> u8 {
        self.0
    }

    pub fn step(self, by: i64) -> Self {
        Self::new(self.0 as i64 + by)
    }

    pub fn name(self) -> &'static str {
        NAMES[(self.0 - 1) as usize]
    }

    /// Interpolate through three anchors. The middle one is where an effect is
    /// meant to sit; a straight line from 1 to 10 would put the default nowhere
    /// in particular.
    pub fn at(self, anchors: [f32; 3]) -> f32 {
        let n = self.0 as f32;
        let [a, b, c] = anchors;
        if n <= 5.0 { a + (b - a) * (n - 1.0) / 4.0 } else { b + (c - b) * (n - 5.0) / 5.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_are_hit_exactly() {
        let a = [40.0, 6.0, 0.9];
        assert_eq!(Level::new(1).at(a), 40.0);
        assert_eq!(Level::new(5).at(a), 6.0);
        assert!((Level::new(10).at(a) - 0.9).abs() < 1e-5);
    }

    #[test]
    fn dial_stops_at_both_ends() {
        assert_eq!(Level::new(1).step(-1).get(), 1);
        assert_eq!(Level::new(10).step(1).get(), 10);
        assert_eq!(Level::new(-400).get(), 1);
        assert_eq!(Level::new(400).get(), 10);
    }

    #[test]
    fn default_is_frame_tear() {
        assert_eq!(Level::default().name(), "FRAME TEAR");
    }
}
