//! Where everything sits in the window, and the shape of the glass.

use crate::config::Housing;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inset(&self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, (self.w - 2.0 * by).max(1.0), (self.h - 2.0 * by).max(1.0))
    }

    pub fn scaled(&self, by: f32) -> Self {
        Self::new(self.x * by, self.y * by, self.w * by, self.h * by)
    }
}

/// All in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    /// Height of the hazard tape, 0 if there is none.
    pub hazard: f32,
    pub status: Rect,
    pub plant: Rect,
    /// Width of the steel around the glass.
    pub bezel: f32,
    pub glass: Rect,
    /// Top left of the character grid.
    pub text: Rect,
    pub cell: (f32, f32),
    pub cols: usize,
    pub rows: usize,
    /// How far the glass bows.
    pub bow: f32,
}

impl Layout {
    pub fn new((width, height): (f32, f32), scale: f32, cell: (f32, f32), housing: &Housing, curvature: f32) -> Self {
        // Furniture gives way before the terminal does.
        let (lw, lh) = (width / scale, height / scale);
        let frame = housing.frame && lw >= 360.0 && lh >= 220.0;
        let status_on = housing.status && lw >= 280.0 && lh >= 160.0;
        let plant_on = housing.plant && lw >= 480.0 && lh >= 300.0;
        let px = |v: f32| (v * scale).round();

        let hazard = if frame { px(7.0) } else { 0.0 };
        let status_h = if status_on { px(27.0) } else { 0.0 };
        let plant_h = if plant_on { px(23.0) } else { 0.0 };
        let bezel = if frame { px(15.0) } else { 0.0 };
        let wall = if frame { px(12.0) } else { 0.0 };

        let status = Rect::new(0.0, hazard, width, status_h);
        let plant = Rect::new(0.0, height - plant_h, width, plant_h);
        let top = hazard + status_h;
        let room = Rect::new(0.0, top, width, (height - top - plant_h).max(1.0));
        let glass = room.inset(wall + bezel);

        let pad = px(if frame { 14.0 } else { 6.0 });
        let inner = glass.inset(pad);
        let cols = ((inner.w / cell.0).floor() as usize).max(2);
        let rows = ((inner.h / cell.1).floor() as usize).max(1);
        let (tw, th) = (cols as f32 * cell.0, rows as f32 * cell.1);
        let text = Rect::new(
            (glass.x + ((glass.w - tw) / 2.0).max(0.0)).round(),
            (glass.y + ((glass.h - th) / 2.0).max(0.0)).round(),
            tw,
            th,
        );
        Self {
            width,
            height,
            scale,
            hazard,
            status,
            plant,
            bezel,
            glass,
            text,
            cell,
            cols,
            rows,
            bow: curvature * 0.06,
        }
    }

    /// Follow a point on the curved glass to the flat picture behind it. The
    /// shader does the same sum, so clicks land on the character that is seen.
    pub fn through_glass(&self, x: f32, y: f32) -> (f32, f32) {
        let g = &self.glass;
        let (hw, hh) = (g.w / 2.0, g.h / 2.0);
        let (cx, cy) = ((x - g.x) / hw - 1.0, (y - g.y) / hh - 1.0);
        let qx = cx * (1.0 + self.bow * cy * cy);
        let qy = cy * (1.0 + self.bow * cx * cx);
        (g.x + (qx + 1.0) * hw, g.y + (qy + 1.0) * hh)
    }

    /// The cell under a point, clamped to the grid, and whether the point is on
    /// the cell's right half.
    pub fn cell_at(&self, x: f32, y: f32) -> (usize, usize, bool) {
        let (x, y) = self.through_glass(x, y);
        let col = ((x - self.text.x) / self.cell.0).max(0.0);
        let row = ((y - self.text.y) / self.cell.1).max(0.0);
        let right = col.fract() >= 0.5 || col >= self.cols as f32;
        ((col as usize).min(self.cols - 1), (row as usize).min(self.rows - 1), right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(w: f32, h: f32, bend: f32) -> Layout {
        Layout::new((w, h), 1.0, (9.0, 19.0), &Housing::default(), bend)
    }

    #[test]
    fn the_grid_stays_on_the_glass() {
        for (w, h) in [(1280.0, 800.0), (640.0, 400.0), (300.0, 200.0), (3840.0, 2160.0)] {
            let l = layout(w, h, 1.0);
            assert!(l.text.x >= l.glass.x && l.text.y >= l.glass.y, "{w}x{h}");
            assert!(l.text.x + l.text.w <= l.glass.x + l.glass.w, "{w}x{h}");
            assert!(l.text.y + l.text.h <= l.glass.y + l.glass.h, "{w}x{h}");
            assert!(l.status.y + l.status.h <= l.glass.y && l.glass.y + l.glass.h <= l.plant.y, "{w}x{h}");
        }
    }

    #[test]
    fn small_windows_keep_the_terminal_and_lose_the_furniture() {
        let l = layout(200.0, 120.0, 0.5);
        assert_eq!((l.hazard, l.bezel, l.status.h, l.plant.h), (0.0, 0.0, 0.0, 0.0));
        let l = layout(1.0, 1.0, 0.5);
        assert!(l.cols >= 2 && l.rows >= 1);
    }

    #[test]
    fn middle_is_true_and_corners_bow() {
        let l = layout(1280.0, 800.0, 1.0);
        let g = l.glass;
        let (mx, my) = (g.x + g.w / 2.0, g.y + g.h / 2.0);
        let (x, y) = l.through_glass(mx, my);
        assert!((x - mx).abs() < 0.01 && (y - my).abs() < 0.01);
        let (x, y) = l.through_glass(g.x, g.y);
        assert!(x < g.x && y < g.y);
    }

    /// Every character can be seen, and clicked.
    #[test]
    fn every_cell_can_be_reached() {
        let l = layout(1280.0, 800.0, 1.0);
        let mut seen = std::collections::HashSet::new();
        for y in l.glass.y as i32..(l.glass.y + l.glass.h) as i32 {
            for x in l.glass.x as i32..(l.glass.x + l.glass.w) as i32 {
                let (c, r, _) = l.cell_at(x as f32 + 0.5, y as f32 + 0.5);
                seen.insert((c, r));
            }
        }
        assert_eq!(seen.len(), l.cols * l.rows);
    }

    #[test]
    fn halves_of_a_cell() {
        let l = layout(1280.0, 800.0, 0.0);
        let (x, y) = (l.text.x + 9.0 * 4.0, l.text.y + 19.0 * 2.0 + 1.0);
        assert_eq!(l.cell_at(x + 1.0, y), (4, 2, false));
        assert_eq!(l.cell_at(x + 8.0, y), (4, 2, true));
        assert_eq!(l.cell_at(-500.0, -500.0), (0, 0, false));
    }
}
