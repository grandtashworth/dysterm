//! The service panel: every setting worth changing by eye, on the glass.

use crate::config::{Config, clamp_size};
use crate::dial::{DEFAULT, Level};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Level,
    Still,
    Curvature,
    Bloom,
    Scanlines,
    Afterglow,
    Grain,
    Convergence,
    Vignette,
    FontSize,
    Frame,
    Status,
    Plant,
}

pub const ITEMS: [(Item, &str); 13] = [
    (Item::Level, "SIGNAL"),
    (Item::Still, "HOLD STILL"),
    (Item::Curvature, "CURVATURE"),
    (Item::Bloom, "BLOOM"),
    (Item::Scanlines, "SCANLINES"),
    (Item::Afterglow, "AFTERGLOW"),
    (Item::Grain, "GRAIN"),
    (Item::Convergence, "MISCONVERGENCE"),
    (Item::Vignette, "VIGNETTE"),
    (Item::FontSize, "TYPE SIZE"),
    (Item::Frame, "HOUSING"),
    (Item::Status, "STATUS RACK"),
    (Item::Plant, "PLANT LINE"),
];

pub enum Value {
    /// 0 to 1, and what to write beside it.
    Meter(f32, String),
    Switch(bool),
}

#[derive(Clone, Debug, Default)]
pub struct Panel {
    pub selected: usize,
    pub message: Option<String>,
}

impl Panel {
    pub fn step(&mut self, by: isize) {
        self.selected = (self.selected as isize + by).rem_euclid(ITEMS.len() as isize) as usize;
        self.message = None;
    }

    /// Turn the selected control one notch. `still` is the state in force,
    /// which may have come from the desktop rather than the config.
    pub fn turn(&mut self, config: &mut Config, still: bool, by: f32) {
        self.message = None;
        let item = ITEMS[self.selected].0;
        if let Some(v) = meter(config, item) {
            // Work in whole steps, so twenty up and twenty down come back.
            *v = (((*v * 20.0).round() + by) / 20.0).clamp(0.0, 1.0);
            return;
        }
        match item {
            Item::Level => config.set_level(config.level().step(by as i64)),
            Item::Still => config.signal.still = Some(!still),
            Item::FontSize => config.font.size = clamp_size((config.font.size * 2.0).round() / 2.0 + by * 0.5),
            Item::Frame => config.housing.frame ^= true,
            Item::Status => config.housing.status ^= true,
            Item::Plant => config.housing.plant ^= true,
            _ => {}
        }
    }

    /// Put everything on the panel back to how it ships.
    pub fn reset(&mut self, config: &mut Config) {
        let fresh = Config::default();
        config.set_level(Level::new(DEFAULT as i64));
        config.signal.still = None;
        config.tube = fresh.tube;
        config.font.size = fresh.font.size;
        config.housing = fresh.housing;
        self.message = Some("FACTORY SETTINGS".into());
    }
}

fn meter(config: &mut Config, item: Item) -> Option<&mut f32> {
    let t = &mut config.tube;
    Some(match item {
        Item::Curvature => &mut t.curvature,
        Item::Bloom => &mut t.bloom,
        Item::Scanlines => &mut t.scanlines,
        Item::Afterglow => &mut t.afterglow,
        Item::Grain => &mut t.grain,
        Item::Convergence => &mut t.convergence,
        Item::Vignette => &mut t.vignette,
        _ => return None,
    })
}

pub fn value(config: &Config, still: bool, item: Item) -> Value {
    let part = |v: f32| Value::Meter(v, format!("{:3.0}", v * 100.0));
    match item {
        Item::Level => Value::Meter(config.level().get() as f32 / 10.0, format!("{:3}", config.level().get())),
        Item::Still => Value::Switch(still),
        Item::Curvature => part(config.tube.curvature),
        Item::Bloom => part(config.tube.bloom),
        Item::Scanlines => part(config.tube.scanlines),
        Item::Afterglow => part(config.tube.afterglow),
        Item::Grain => part(config.tube.grain),
        Item::Convergence => part(config.tube.convergence),
        Item::Vignette => part(config.tube.vignette),
        Item::FontSize => Value::Meter((config.font.size - 5.0) / 31.0, format!("{:>3}", config.font.size)),
        Item::Frame => Value::Switch(config.housing.frame),
        Item::Status => Value::Switch(config.housing.status),
        Item::Plant => Value::Switch(config.housing.plant),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_does_something_and_can_be_undone() {
        for (i, (item, name)) in ITEMS.iter().enumerate() {
            let start = Config::default();
            let mut c = start.clone();
            let mut p = Panel { selected: i, message: None };
            p.turn(&mut c, false, 1.0);
            assert_ne!(c, start, "{name}");
            p.turn(&mut c, *item == Item::Still, -1.0);
            if *item == Item::Still {
                assert_eq!(c.signal.still, Some(false));
            } else {
                assert_eq!(c, start, "{name}");
            }
        }
    }

    #[test]
    fn controls_stop_at_their_ends() {
        for i in 0..ITEMS.len() {
            let mut c = Config::default();
            let mut p = Panel { selected: i, message: None };
            for _ in 0..501 {
                p.turn(&mut c, false, 1.0);
            }
            assert!(c.tube.bloom <= 1.0 && c.font.size <= 72.0 && c.level().get() <= 10);
            for _ in 0..501 {
                p.turn(&mut c, false, -1.0);
            }
            assert!(c.tube.bloom >= 0.0 && c.font.size >= 5.0 && c.level().get() >= 1);
        }
    }

    #[test]
    fn selection_wraps() {
        let mut p = Panel::default();
        p.step(-1);
        assert_eq!(p.selected, ITEMS.len() - 1);
        p.step(1);
        assert_eq!(p.selected, 0);
    }
}
