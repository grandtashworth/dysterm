//! Line-drawing, block and braille characters, drawn to the exact cell.
//!
//! A font draws these to its own metrics, which leaves hairline gaps between
//! cells. Drawing them here makes every border join.

/// An alpha mask `w` by `h`, or `None` if this is not a character we draw.
/// `stroke` is the thickness of a light line in pixels.
pub fn draw(c: char, w: usize, h: usize, stroke: f32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    let mut m = Mask { w, h, px: vec![0; w * h] };
    let t = stroke.round().max(1.0);
    let u = c as u32;
    match u {
        0x2504..=0x250b | 0x254c..=0x254f => dashes(&mut m, u, t),
        0x256d..=0x2570 => arc(&mut m, u, t),
        0x2571..=0x2573 => diagonal(&mut m, u, t),
        0x2500..=0x257f => lines(&mut m, ARMS[(u - 0x2500) as usize], t),
        0x2580..=0x259f => block(&mut m, u),
        0x2800..=0x28ff => braille(&mut m, u - 0x2800),
        0xe0b0..=0xe0b3 => powerline(&mut m, u, t),
        _ => return None,
    }
    Some(m.px)
}

struct Mask {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Mask {
    /// Fill a rectangle snapped to whole pixels, so straight lines stay sharp.
    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.shade(x0, y0, x1, y1, 255);
    }

    fn shade(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, a: u8) {
        let clip = |v: f32, max: usize| v.round().clamp(0.0, max as f32) as usize;
        for y in clip(y0, self.h)..clip(y1, self.h) {
            for x in clip(x0, self.w)..clip(x1, self.w) {
                let p = &mut self.px[y * self.w + x];
                *p = (*p).max(a);
            }
        }
    }

    /// Fill by signed distance in pixels: negative is inside.
    fn field(&mut self, distance: impl Fn(f32, f32) -> f32) {
        for y in 0..self.h {
            for x in 0..self.w {
                let d = distance(x as f32 + 0.5, y as f32 + 0.5);
                let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let p = &mut self.px[y * self.w + x];
                *p = (*p).max(a);
            }
        }
    }
}

/// Weights of the arms: up, right, down, left. 0 none, 1 light, 2 heavy,
/// 3 double. Indexed from U+2500. Characters drawn elsewhere are zero.
#[rustfmt::skip]
const ARMS: [[u8; 4]; 128] = [
    // 2500
    [0,1,0,1],[0,2,0,2],[1,0,1,0],[2,0,2,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],
    [0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,1,1,0],[0,2,1,0],[0,1,2,0],[0,2,2,0],
    // 2510
    [0,0,1,1],[0,0,1,2],[0,0,2,1],[0,0,2,2],[1,1,0,0],[1,2,0,0],[2,1,0,0],[2,2,0,0],
    [1,0,0,1],[1,0,0,2],[2,0,0,1],[2,0,0,2],[1,1,1,0],[1,2,1,0],[2,1,1,0],[1,1,2,0],
    // 2520
    [2,1,2,0],[2,2,1,0],[1,2,2,0],[2,2,2,0],[1,0,1,1],[1,0,1,2],[2,0,1,1],[1,0,2,1],
    [2,0,2,1],[2,0,1,2],[1,0,2,2],[2,0,2,2],[0,1,1,1],[0,1,1,2],[0,2,1,1],[0,2,1,2],
    // 2530
    [0,1,2,1],[0,1,2,2],[0,2,2,1],[0,2,2,2],[1,1,0,1],[1,1,0,2],[1,2,0,1],[1,2,0,2],
    [2,1,0,1],[2,1,0,2],[2,2,0,1],[2,2,0,2],[1,1,1,1],[1,1,1,2],[1,2,1,1],[1,2,1,2],
    // 2540
    [2,1,1,1],[1,1,2,1],[2,1,2,1],[2,1,1,2],[2,2,1,1],[1,1,2,2],[1,2,2,1],[2,2,1,2],
    [1,2,2,2],[2,1,2,2],[2,2,2,1],[2,2,2,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],
    // 2550
    [0,3,0,3],[3,0,3,0],[0,3,1,0],[0,1,3,0],[0,3,3,0],[0,0,1,3],[0,0,3,1],[0,0,3,3],
    [1,3,0,0],[3,1,0,0],[3,3,0,0],[1,0,0,3],[3,0,0,1],[3,0,0,3],[1,3,1,0],[3,1,3,0],
    // 2560
    [3,3,3,0],[1,0,1,3],[3,0,3,1],[3,0,3,3],[0,3,1,3],[0,1,3,1],[0,3,3,3],[1,3,0,3],
    [3,1,0,1],[3,3,0,3],[1,3,1,3],[3,1,3,1],[3,3,3,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],
    // 2570
    [0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,1],[1,0,0,0],[0,1,0,0],[0,0,1,0],
    [0,0,0,2],[2,0,0,0],[0,2,0,0],[0,0,2,0],[0,2,0,1],[1,0,2,0],[0,1,0,2],[2,0,1,0],
];

fn weight(w: u8, t: f32) -> f32 {
    if w == 2 { (t * 2.0).max(t + 1.0) } else { t }
}

/// Left or top edge of a stroke `t` thick centred in `size`, on a whole pixel
/// so that neighbouring cells agree.
fn centred(size: usize, t: f32) -> f32 {
    ((size as f32 - t) / 2.0).floor()
}

fn lines(m: &mut Mask, arms: [u8; 4], t: f32) {
    let (w, h) = (m.w as f32, m.h as f32);
    let gap = t.max((m.w as f32 / 8.0).round()) + if t > 1.0 { 0.0 } else { 1.0 };
    let (cx, cy) = (centred(m.w, t), centred(m.h, t));

    for (i, &arm) in arms.iter().enumerate() {
        if arm == 0 {
            continue;
        }
        // Arms 0 and 2 run vertically. `out` points away from the middle.
        let vertical = i % 2 == 0;
        let out = if i == 1 || i == 2 { 1.0 } else { -1.0 };
        let (across, along, end) = if vertical { (cx, cy, h) } else { (cy, cx, w) };
        // The perpendicular arms, towards lower and higher coordinates.
        let (low, high) = if vertical { (arms[3], arms[1]) } else { (arms[0], arms[2]) };
        let opposite = arms[(i + 2) % 4];

        let mut stroke = |offset: f32, thick: f32, inner: f32| {
            // `inner` is how far from the middle the stroke starts.
            let (a0, a1) = if out > 0.0 { (along + inner, end) } else { (0.0, along + t - inner) };
            let b0 = across + offset - ((thick - t) / 2.0).floor();
            if vertical {
                m.rect(b0, a0, b0 + thick, a1);
            } else {
                m.rect(a0, b0, a1, b0 + thick);
            }
        };

        if arm == 3 {
            for side in [-1.0, 1.0] {
                let (near, far) = if side < 0.0 { (low, high) } else { (high, low) };
                let inner = match (near, far) {
                    (3, _) => gap,
                    (_, 3) => -gap,
                    _ => 0.0,
                };
                stroke(side * gap, t, inner);
            }
        } else {
            let thick = weight(arm, t);
            let inner = match (low == 3, high == 3) {
                (true, true) if opposite == 0 => gap,
                (true, false) | (false, true) if opposite == 0 => -gap,
                // Reach under a heavier crossing line so the corner is filled.
                _ => -((weight(low.max(high), t) - t) / 2.0).ceil(),
            };
            stroke(0.0, thick, inner);
        }
    }
}

fn dashes(m: &mut Mask, u: u32, t: f32) {
    let (count, rest) = match u {
        0x2504..=0x2507 => (3, u - 0x2504),
        0x2508..=0x250b => (4, u - 0x2508),
        _ => (2, u - 0x254c),
    };
    let (vertical, heavy) = (rest & 2 != 0, rest & 1 != 0);
    let thick = weight(if heavy { 2 } else { 1 }, t);
    let length = if vertical { m.h } else { m.w } as f32;
    let step = length / count as f32;
    let space = (step * 0.35).max(1.0);
    for i in 0..count {
        let a = step * i as f32 + space / 2.0;
        let b = a + step - space;
        if vertical {
            let x = centred(m.w, t) - ((thick - t) / 2.0).floor();
            m.rect(x, a, x + thick, b);
        } else {
            let y = centred(m.h, t) - ((thick - t) / 2.0).floor();
            m.rect(a, y, b, y + thick);
        }
    }
}

fn arc(m: &mut Mask, u: u32, t: f32) {
    let (w, h) = (m.w as f32, m.h as f32);
    let (cx, cy) = (centred(m.w, t) + t / 2.0, centred(m.h, t) + t / 2.0);
    let r = cx.min(cy).min(w - cx).min(h - cy);
    // Which way the two arms leave: right or left, down or up.
    let (sx, sy) = match u {
        0x256d => (1.0, 1.0),
        0x256e => (-1.0, 1.0),
        0x256f => (-1.0, -1.0),
        _ => (1.0, -1.0),
    };
    m.field(|x, y| {
        // Mirror so the arc always opens right and down.
        let (dx, dy) = ((x - cx) * sx, (y - cy) * sy);
        let d = if dx > r {
            dy.abs()
        } else if dy > r {
            dx.abs()
        } else {
            ((dx - r).hypot(dy - r) - r).abs()
        };
        d - t / 2.0
    });
}

fn diagonal(m: &mut Mask, u: u32, t: f32) {
    let (w, h) = (m.w as f32, m.h as f32);
    let len = w.hypot(h);
    // Distance to the line through opposite corners.
    let rising = move |x: f32, y: f32| ((x * h + y * w - w * h) / len).abs() - t / 2.0;
    let falling = move |x: f32, y: f32| ((x * h - y * w) / len).abs() - t / 2.0;
    if u != 0x2572 {
        m.field(rising);
    }
    if u != 0x2571 {
        m.field(falling);
    }
}

fn block(m: &mut Mask, u: u32) {
    let (w, h) = (m.w as f32, m.h as f32);
    let (mx, my) = ((w / 2.0).round(), (h / 2.0).round());
    match u {
        0x2580 => m.rect(0.0, 0.0, w, my),
        0x2581..=0x2588 => m.rect(0.0, h - h * (u - 0x2580) as f32 / 8.0, w, h),
        0x2589..=0x258f => m.rect(0.0, 0.0, w * (0x2590 - u) as f32 / 8.0, h),
        0x2590 => m.rect(mx, 0.0, w, h),
        0x2591..=0x2593 => m.shade(0.0, 0.0, w, h, (64 * (u - 0x2590)) as u8),
        0x2594 => m.rect(0.0, 0.0, w, (h / 8.0).max(1.0)),
        0x2595 => m.rect(w - (w / 8.0).max(1.0), 0.0, w, h),
        _ => {
            // Quadrants: upper left, upper right, lower left, lower right.
            let set: u8 = match u {
                0x2596 => 0b0010,
                0x2597 => 0b0001,
                0x2598 => 0b1000,
                0x2599 => 0b1011,
                0x259a => 0b1001,
                0x259b => 0b1110,
                0x259c => 0b1101,
                0x259d => 0b0100,
                0x259e => 0b0110,
                _ => 0b0111,
            };
            for (bit, x0, y0, x1, y1) in
                [(8, 0.0, 0.0, mx, my), (4, mx, 0.0, w, my), (2, 0.0, my, mx, h), (1, mx, my, w, h)]
            {
                if set & bit != 0 {
                    m.rect(x0, y0, x1, y1);
                }
            }
        }
    }
}

fn braille(m: &mut Mask, bits: u32) {
    const DOTS: [(f32, f32); 8] = [(0., 0.), (0., 1.), (0., 2.), (1., 0.), (1., 1.), (1., 2.), (0., 3.), (1., 3.)];
    let (w, h) = (m.w as f32, m.h as f32);
    let r = (w / 4.0).min(h / 8.0) * 0.62;
    for (i, (col, row)) in DOTS.iter().enumerate() {
        if bits & (1 << i) != 0 {
            let (x0, y0) = ((col + 0.5) * w / 2.0, (row + 0.5) * h / 4.0);
            m.field(|x, y| (x - x0).hypot(y - y0) - r.max(0.7));
        }
    }
}

fn powerline(m: &mut Mask, u: u32, t: f32) {
    let (w, h) = (m.w as f32, m.h as f32);
    let solid = u % 2 == 0;
    let flip = u >= 0xe0b2;
    let len = w.hypot(h / 2.0);
    m.field(|x, y| {
        let x = if flip { w - x } else { x };
        // Distance past the slanted edge, folded about the middle row.
        let d = (x * h / 2.0 - w * (h / 2.0 - (y - h / 2.0).abs())) / len;
        if solid { d } else { (d + t / 2.0).abs() - t / 2.0 }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 10;
    const H: usize = 21;

    fn get(c: char) -> Vec<u8> {
        draw(c, W, H, 1.0).unwrap()
    }

    /// Which pixels are lit along one edge of the cell.
    fn edge(m: &[u8], side: usize) -> Vec<bool> {
        match side {
            0 => (0..W).map(|x| m[x] > 127).collect(),
            1 => (0..H).map(|y| m[y * W + W - 1] > 127).collect(),
            2 => (0..W).map(|x| m[(H - 1) * W + x] > 127).collect(),
            _ => (0..H).map(|y| m[y * W] > 127).collect(),
        }
    }

    #[test]
    fn every_arm_reaches_its_edge_and_no_other() {
        for (i, arms) in ARMS.iter().enumerate() {
            if *arms == [0; 4] {
                continue;
            }
            let c = char::from_u32(0x2500 + i as u32).unwrap();
            let m = get(c);
            for (side, arm) in arms.iter().enumerate() {
                let lit = edge(&m, side).contains(&true);
                assert_eq!(lit, *arm != 0, "{c} side {side}");
            }
        }
    }

    #[test]
    fn neighbours_join() {
        // Same weight on facing edges means the same pixels are lit.
        for (a, b) in [('─', '┐'), ('═', '╗'), ('━', '┓'), ('─', '╮'), ('═', '╣')] {
            assert_eq!(edge(&get(a), 1), edge(&get(b), 3), "{a}{b}");
        }
        for (a, b) in [('┌', '│'), ('╔', '║'), ('┏', '┃'), ('╭', '│'), ('╦', '║')] {
            assert_eq!(edge(&get(a), 2), edge(&get(b), 0), "{a}{b}");
        }
    }

    #[test]
    fn blocks_tile_without_gaps() {
        assert!(get('█').iter().all(|&a| a == 255));
        let (up, down) = (get('▀'), get('▄'));
        let (left, right) = (get('▌'), get('▐'));
        for i in 0..W * H {
            assert!(up[i] ^ down[i] == 255, "half blocks overlap or gap at {i}");
            assert!(left[i] ^ right[i] == 255, "side blocks overlap or gap at {i}");
        }
    }

    #[test]
    fn braille_dots() {
        assert!(get('\u{2800}').iter().all(|&a| a == 0));
        assert!(get('\u{28ff}').iter().filter(|&&a| a > 0).count() > 8);
    }

    #[test]
    fn tiny_cells_do_not_panic() {
        for u in (0x2500..0x25a0).chain(0x2800..0x2900).chain(0xe0b0..0xe0b4) {
            let c = char::from_u32(u).unwrap();
            for (w, h) in [(1, 1), (2, 3), (3, 5), (40, 90)] {
                assert_eq!(draw(c, w, h, 3.0).unwrap().len(), w * h);
            }
        }
        assert!(draw('a', 10, 20, 1.0).is_none());
    }
}
