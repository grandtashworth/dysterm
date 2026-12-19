//! The fault engine: one machine failing in several different ways.
//!
//! Two rules govern everything here.
//!
//! 1. **Nothing here can reach the terminal's text.** Faults on the glass only
//!    ever add or remove light ([`Tear`], [`Speck`], `flicker`). Faults that
//!    move or corrupt characters ([`LabelFault`]) name a piece of furniture,
//!    and [`Label`] has no variant for the grid.
//! 2. **Everything restores exactly.** A fault is a value with an expiry. The
//!    thing it damages is never edited, so when the fault lapses there is
//!    nothing left to put back.

use crate::dial::Level;

/// Furniture that may be damaged. Deliberately has no variant for the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    Name,
    State,
    Dial,
    Plant,
    Runes,
}

const LABELS: [Label; 5] = [Label::Name, Label::State, Label::Dial, Label::Plant, Label::Runes];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    /// Knocked sideways, in logical pixels.
    Displace(f32),
    /// This share of the characters replaced with block glyphs.
    Corrupt { share: f32, seed: u32 },
    /// Dimmed by this fraction.
    Dropout(f32),
    /// Glowing brighter than it should.
    Surge,
}

#[derive(Clone, Copy, Debug)]
pub struct LabelFault {
    pub label: Label,
    pub damage: Damage,
    until: f64,
}

/// A band of light across the glass. `y` is 0..1 down the tube.
#[derive(Clone, Copy, Debug)]
pub struct Tear {
    pub y: f32,
    pub height: f32,
    pub strength: f32,
    /// 0 is phosphor, 1 is alarm red.
    pub hue: f32,
    until: f64,
}

/// A pixel stuck on.
#[derive(Clone, Copy, Debug)]
pub struct Speck {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    until: f64,
}

pub const MAX_TEARS: usize = 8;
pub const MAX_SPECKS: usize = 8;

/// How hard, how many at once, how often, and for how long, at 1 / 5 / 10.
struct Fault {
    mag: [f32; 3],
    take: [f32; 3],
    odds: [f32; 3],
    ms: [f32; 3],
}

const DISPLACE: Fault =
    Fault { mag: [2.0, 7.0, 22.0], take: [1.0, 2.0, 4.0], odds: [0.55, 0.90, 1.0], ms: [60.0, 150.0, 260.0] };
const TEAR: Fault =
    Fault { mag: [0.10, 0.22, 0.50], take: [1.0, 3.0, 7.0], odds: [0.12, 0.70, 1.0], ms: [50.0, 120.0, 200.0] };
const CORRUPT: Fault =
    Fault { mag: [0.08, 0.30, 0.60], take: [1.0, 2.0, 4.0], odds: [0.06, 0.45, 0.95], ms: [90.0, 220.0, 430.0] };
const DROPOUT: Fault =
    Fault { mag: [0.15, 0.40, 0.75], take: [1.0, 2.0, 4.0], odds: [0.05, 0.40, 0.90], ms: [40.0, 110.0, 220.0] };
const SURGE: Fault =
    Fault { mag: [1.0, 1.0, 1.0], take: [1.0, 2.0, 5.0], odds: [0.10, 0.45, 0.90], ms: [140.0, 300.0, 520.0] };
const FLICKER: Fault =
    Fault { mag: [0.02, 0.10, 0.30], take: [1.0, 2.0, 4.0], odds: [0.30, 0.60, 1.0], ms: [25.0, 45.0, 80.0] };
const DUST: Fault =
    Fault { mag: [0.5, 0.8, 1.2], take: [1.0, 3.0, 8.0], odds: [0.15, 0.60, 0.95], ms: [2500.0, 7000.0, 16000.0] };

/// Seconds between one look for trouble and the next.
const PERIOD: [f32; 3] = [40.0, 6.0, 0.9];

/// How many short faults may stand at once, so level 10 is still a terminal.
const MAX_LIVE: [f32; 3] = [2.0, 7.0, 16.0];

pub struct Glitch {
    rng: Rng,
    next: f64,
    pub tears: Vec<Tear>,
    pub specks: Vec<Speck>,
    pub labels: Vec<LabelFault>,
    flickers: Vec<(f64, f64, f32)>,
}

impl Glitch {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            next: 1.0,
            tears: Vec::new(),
            specks: Vec::new(),
            labels: Vec::new(),
            flickers: Vec::new(),
        }
    }

    /// Advance to `now` (seconds). Returns whether any furniture changed and
    /// so has to be redrawn.
    pub fn update(&mut self, now: f64, level: Level, still: bool) -> bool {
        let before = self.labels.len();
        if still {
            let had = before > 0;
            self.clear();
            // Wait a full period after stillness is lifted.
            self.next = now + level.at(PERIOD) as f64;
            return had;
        }
        self.tears.retain(|f| f.until > now);
        self.specks.retain(|f| f.until > now);
        self.labels.retain(|f| f.until > now);
        self.flickers.retain(|f| f.1 > now);
        let mut changed = self.labels.len() != before;

        if now >= self.next {
            let settled = self.labels.len();
            self.fire(now, level);
            changed |= self.labels.len() != settled;
            let period = level.at(PERIOD) as f64;
            self.next = now + period * (0.5 + self.rng.unit() as f64);
        }
        changed
    }

    /// Light multiplier for the tube. Only ever dims.
    pub fn flicker(&self, now: f64) -> f32 {
        let dip = self
            .flickers
            .iter()
            .filter(|(from, until, _)| *from <= now && now < *until)
            .map(|f| f.2)
            .fold(0.0f32, f32::max);
        1.0 - dip
    }

    /// When something next starts or ends, so an idle window can sleep.
    pub fn next_change(&self) -> f64 {
        let ends = self
            .tears
            .iter()
            .map(|f| f.until)
            .chain(self.specks.iter().map(|f| f.until))
            .chain(self.labels.iter().map(|f| f.until))
            .chain(self.flickers.iter().map(|f| f.1));
        ends.fold(self.next, f64::min)
    }

    /// Whether the glass is showing a fault that needs full frame rate.
    pub fn is_live(&self) -> bool {
        !self.tears.is_empty() || !self.labels.is_empty() || !self.flickers.is_empty()
    }

    pub fn clear(&mut self) {
        self.tears.clear();
        self.specks.clear();
        self.labels.clear();
        self.flickers.clear();
    }

    fn fire(&mut self, now: f64, level: Level) {
        let cap = level.at(MAX_LIVE).round() as usize;

        for _ in 0..self.take(&TEAR, level) {
            if self.tears.len() < MAX_TEARS && self.live() < cap {
                let until = self.until(&TEAR, level, now);
                self.tears.push(Tear {
                    y: self.rng.unit(),
                    height: 2.0 + self.rng.unit() * 16.0,
                    strength: level.at(TEAR.mag) * (0.6 + 0.4 * self.rng.unit()),
                    hue: if self.rng.unit() < 0.25 { 1.0 } else { 0.0 },
                    until,
                });
            }
        }
        for _ in 0..self.take(&DISPLACE, level) {
            let reach = level.at(DISPLACE.mag);
            let sign = if self.rng.unit() < 0.5 { -1.0 } else { 1.0 };
            let by = sign * reach * (0.4 + 0.6 * self.rng.unit());
            self.damage(Damage::Displace(by), &DISPLACE, level, now, cap);
        }
        for _ in 0..self.take(&CORRUPT, level) {
            let seed = self.rng.draw();
            self.damage(Damage::Corrupt { share: level.at(CORRUPT.mag), seed }, &CORRUPT, level, now, cap);
        }
        for _ in 0..self.take(&DROPOUT, level) {
            self.damage(Damage::Dropout(level.at(DROPOUT.mag)), &DROPOUT, level, now, cap);
        }
        for _ in 0..self.take(&SURGE, level) {
            self.damage(Damage::Surge, &SURGE, level, now, cap);
        }
        // Flicker comes as a short burst of separate dips.
        let mut at = now;
        for _ in 0..self.take(&FLICKER, level) {
            let long = level.at(FLICKER.ms) as f64 / 1000.0;
            self.flickers.push((at, at + long, level.at(FLICKER.mag)));
            at += long * (1.5 + 2.0 * self.rng.unit() as f64);
        }
        for _ in 0..self.take(&DUST, level) {
            if self.specks.len() < MAX_SPECKS {
                let until = self.until(&DUST, level, now);
                self.specks.push(Speck { x: self.rng.unit(), y: self.rng.unit(), size: level.at(DUST.mag), until });
            }
        }
    }

    fn live(&self) -> usize {
        self.tears.len() + self.labels.len()
    }

    fn take(&mut self, fault: &Fault, level: Level) -> usize {
        if self.rng.unit() >= level.at(fault.odds) {
            return 0;
        }
        let most = level.at(fault.take).round().max(1.0);
        1 + (self.rng.unit() * most) as usize % most as usize
    }

    fn until(&mut self, fault: &Fault, level: Level, now: f64) -> f64 {
        now + level.at(fault.ms) as f64 / 1000.0 * (0.6 + 0.8 * self.rng.unit() as f64)
    }

    fn damage(&mut self, damage: Damage, fault: &Fault, level: Level, now: f64, cap: usize) {
        if self.live() >= cap {
            return;
        }
        let label = LABELS[self.rng.draw() as usize % LABELS.len()];
        let until = self.until(fault, level, now);
        self.labels.push(LabelFault { label, damage, until });
    }
}

/// xorshift32. Small, seedable, and good enough to choose what breaks.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    pub fn draw(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// 0.0 up to, but not including, 1.0.
    pub fn unit(&mut self) -> f32 {
        (self.draw() >> 8) as f32 / (1u32 << 24) as f32
    }
}

const BLOCKS: [char; 6] = ['░', '▒', '▓', '█', '▚', '▞'];

/// What a damaged label says. Always the same number of characters as `text`,
/// so nothing beside it moves.
pub fn corrupted(text: &str, share: f32, seed: u32) -> String {
    let mut rng = Rng::new(seed);
    text.chars()
        .map(|c| {
            let hit = rng.unit() < share;
            let block = BLOCKS[rng.draw() as usize % BLOCKS.len()];
            if hit && c != ' ' { block } else { c }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the engine for `secs` and count faults fired.
    fn run(level: i64, secs: f64) -> usize {
        let mut g = Glitch::new(7);
        let (mut seen, mut now) = (0, 0.0);
        while now < secs {
            let had = g.tears.len() + g.labels.len();
            g.update(now, Level::new(level), false);
            seen += (g.tears.len() + g.labels.len()).saturating_sub(had);
            now += 1.0 / 60.0;
        }
        seen
    }

    #[test]
    fn the_dial_never_runs_backwards() {
        let (low, mid, high) = (run(1, 600.0), run(5, 600.0), run(10, 600.0));
        assert!(low < mid && mid < high, "{low} {mid} {high}");
    }

    #[test]
    fn clean_signal_is_a_rumour() {
        // A handful in ten minutes, but not none: 1 is quiet, it is not off.
        let n = run(1, 600.0);
        assert!((1..60).contains(&n), "{n}");
    }

    #[test]
    fn stillness_clears_everything_and_keeps_it_clear() {
        let mut g = Glitch::new(3);
        for i in 0..2000 {
            g.update(i as f64 / 60.0, Level::new(10), false);
        }
        for i in 2000..4000 {
            g.update(i as f64 / 60.0, Level::new(10), true);
            assert!(!g.is_live() && g.specks.is_empty());
            assert_eq!(g.flicker(i as f64 / 60.0), 1.0);
        }
    }

    #[test]
    fn faults_expire() {
        let mut g = Glitch::new(11);
        g.fire(0.0, Level::new(10));
        assert!(g.is_live());
        g.next = f64::MAX;
        g.update(60.0, Level::new(10), false);
        assert!(!g.is_live() && g.specks.is_empty());
    }

    #[test]
    fn flicker_only_dims() {
        let mut g = Glitch::new(5);
        for i in 0..6000 {
            let now = i as f64 / 60.0;
            g.update(now, Level::new(10), false);
            let f = g.flicker(now);
            assert!((0.5..=1.0).contains(&f), "{f}");
        }
    }

    #[test]
    fn corruption_keeps_the_width() {
        let text = "SYSTEM // RUNNING";
        for seed in 1..200 {
            let bad = corrupted(text, 0.6, seed);
            assert_eq!(bad.chars().count(), text.chars().count());
            for (a, b) in text.chars().zip(bad.chars()) {
                assert_eq!(a == ' ', b == ' ');
            }
        }
        assert_eq!(corrupted(text, 0.0, 9), text);
    }
}
