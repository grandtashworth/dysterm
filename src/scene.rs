//! Turning the grid and the furniture into quads.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Point;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, point_to_viewport};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use bytemuck::{Pod, Zeroable};
use unicode_width::UnicodeWidthChar;

use crate::config::Config;
use crate::font::{Face, Fonts, Glyph};
use crate::glitch::{Damage, Label, LabelFault, corrupted};
use crate::layout::{Layout, Rect};
use crate::palette::{self, Palette};
use crate::panel::{self, Panel, Value};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Quad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub kind: u32,
}

const SOLID: u32 = 0;
const MASK: u32 = 1;
const COLOR: u32 = 2;
const CURL: u32 = 3;
const LAMP: u32 = 4;

pub struct Tab<'a> {
    pub title: &'a str,
    pub active: bool,
    pub rang: bool,
}

/// Everything there is to show, apart from the grid.
pub struct View<'a> {
    pub layout: &'a Layout,
    pub supersample: u32,
    pub config: &'a Config,
    pub palette: &'a Palette,
    pub focused: bool,
    pub cursor_lit: bool,
    pub still: bool,
    pub alarm: bool,
    pub ended: bool,
    pub tabs: Vec<Tab<'a>>,
    pub plant: &'a str,
    pub runes: &'a str,
    pub faults: &'a [LabelFault],
    pub preedit: &'a str,
    pub panel: Option<&'a Panel>,
    /// A link under the pointer: row, first column, one past the last.
    pub link: Option<(usize, usize, usize)>,
}

/// Furniture that can be clicked, in window pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits {
    pub tabs: Vec<Rect>,
    pub dial: Option<Rect>,
}

pub fn build<L: EventListener>(view: &View<'_>, term: &Term<L>, fonts: &mut Fonts, quads: &mut Vec<Quad>) -> Hits {
    // If the atlas fills part way through, start again with an empty one. A
    // second failure means one screen needs more than an atlas holds, and
    // then some characters are missing rather than everything.
    for attempt in 0..2 {
        quads.clear();
        let hits = Painter { view, fonts, quads, s: view.supersample as f32 }.paint(term);
        if !fonts.is_full() || attempt == 1 {
            return hits;
        }
        fonts.reset();
    }
    unreachable!()
}

struct Painter<'a> {
    view: &'a View<'a>,
    fonts: &'a mut Fonts,
    quads: &'a mut Vec<Quad>,
    /// Picture pixels per window pixel.
    s: f32,
}

fn rgba(c: Rgb, a: f32) -> [f32; 4] {
    [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0, a]
}

impl Painter<'_> {
    fn paint<L: EventListener>(mut self, term: &Term<L>) -> Hits {
        self.grid(term);
        if let Some(panel) = self.view.panel {
            self.panel(panel);
        }
        let hits = self.status();
        self.plant();
        hits
    }

    fn shape(&mut self, kind: u32, r: Rect, color: Rgb, a: f32) {
        self.quads.push(Quad { rect: [r.x, r.y, r.w, r.h], uv: [0.0; 4], color: rgba(color, a), kind });
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        self.shape(SOLID, Rect::new(x, y, w, h), color, 1.0);
    }

    fn glyph(&mut self, g: &Glyph, x: f32, baseline: f32, color: Rgb, a: f32) {
        if g.width > 0.0 {
            self.quads.push(Quad {
                rect: [x + g.left, baseline - g.top, g.width, g.height],
                uv: g.uv.map(|v| v as f32),
                color: rgba(color, a),
                kind: if g.color { COLOR } else { MASK },
            });
        }
    }

    // ---- the grid ----------------------------------------------------------

    fn grid<L: EventListener>(&mut self, term: &Term<L>) {
        let view = self.view;
        let content = term.renderable_content();
        let (overrides, selection) = (content.colors, content.selection);
        let offset = content.display_offset;
        let m = self.fonts.metrics;
        let (x0, y0) = ((view.layout.text.x * self.s).round(), (view.layout.text.y * self.s).round());

        // A program may have set the ground colour; then the whole glass is it.
        let ground = view.palette.resolve(Color::Named(NamedColor::Background), overrides);
        if ground != view.palette.background {
            let g = view.layout.glass.scaled(self.s);
            self.fill(g.x, g.y, g.w, g.h, ground);
        }

        let cursor = content.cursor;
        let cursor_at = point_to_viewport(offset, cursor.point);
        let composing = !view.preedit.is_empty();
        let shape = match cursor.shape {
            CursorShape::Hidden => CursorShape::Hidden,
            _ if composing || view.ended => CursorShape::Hidden,
            CursorShape::Block if !view.focused => CursorShape::HollowBlock,
            _ if !view.cursor_lit && view.focused => CursorShape::Hidden,
            s => s,
        };
        let cursor_color = view.palette.resolve(Color::Named(NamedColor::Cursor), overrides);

        // Grounds first, then characters, so nothing is cut off by the
        // background of the cell after it.
        let mut inks: Vec<(Point<usize>, &Cell, Rgb)> = Vec::new();
        let mut run: Option<(Rect, Rgb)> = None;
        for indexed in content.display_iter {
            let Some(at) = point_to_viewport(offset, indexed.point) else { continue };
            if at.line >= view.layout.rows || at.column.0 >= view.layout.cols {
                continue;
            }
            let cell = indexed.cell;
            let (mut ink, mut bg) = self.colors(cell, overrides);
            let chosen = selection.is_some_and(|s| s.contains(indexed.point));
            if chosen {
                bg = view.palette.selection;
                if palette::contrast(ink, bg) < 3.0 {
                    ink = view.palette.foreground;
                }
            }
            if Some(at) == cursor_at && shape == CursorShape::Block {
                (ink, bg) = (ground, cursor_color);
            }

            let (x, y) = (x0 + at.column.0 as f32 * m.cell_w, y0 + at.line as f32 * m.cell_h);
            let wide = if cell.flags.contains(Flags::WIDE_CHAR) { 2.0 } else { 1.0 };
            match &mut run {
                Some((r, c)) if *c == bg && r.y == y && x <= r.x + r.w => {
                    r.w = r.w.max(x + m.cell_w * wide - r.x);
                }
                _ => {
                    if let Some((r, c)) = run.take() {
                        self.fill(r.x, r.y, r.w, r.h, c);
                    }
                    if bg != ground {
                        run = Some((Rect::new(x, y, m.cell_w * wide, m.cell_h), bg));
                    }
                }
            }

            let spacer = cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
            let blank = matches!(cell.c, ' ' | '\t' | '\0') && cell.zerowidth().is_none();
            let lined = cell.flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
            if !spacer && !cell.flags.contains(Flags::HIDDEN) && (!blank || lined) {
                inks.push((at, cell, ink));
            }
        }
        if let Some((r, c)) = run {
            self.fill(r.x, r.y, r.w, r.h, c);
        }

        for (at, cell, ink) in inks {
            let (x, y) = (x0 + at.column.0 as f32 * m.cell_w, y0 + at.line as f32 * m.cell_h);
            let face =
                Face::Body { bold: cell.flags.contains(Flags::BOLD), italic: cell.flags.contains(Flags::ITALIC) };
            for c in std::iter::once(cell.c).chain(cell.zerowidth().unwrap_or_default().iter().copied()) {
                // Variation selectors and joiners have no picture of their own.
                if matches!(c, ' ' | '\t' | '\0' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}') {
                    continue;
                }
                if let Some(g) = self.fonts.glyph(c, face) {
                    self.glyph(&g, x, y + m.baseline, ink, 1.0);
                }
            }
            let width = m.cell_w * if cell.flags.contains(Flags::WIDE_CHAR) { 2.0 } else { 1.0 };
            let line = cell.underline_color().map_or(ink, |c| view.palette.resolve(c, overrides));
            self.underline(cell.flags, x, y, width, line);
            if cell.flags.contains(Flags::STRIKEOUT) {
                self.fill(x, y + m.strikeout, width, m.stroke, ink);
            }
        }

        if let Some((row, from, to)) = view.link {
            let (x, w) = (x0 + from as f32 * m.cell_w, (to - from) as f32 * m.cell_w);
            self.fill(x, y0 + row as f32 * m.cell_h + m.underline, w, m.stroke, palette::PHOSPHOR_HI);
        }
        if let Some(at) = cursor_at.filter(|p| p.line < view.layout.rows) {
            let (x, y) = (x0 + at.column.0 as f32 * m.cell_w, y0 + at.line as f32 * m.cell_h);
            let t = (m.stroke * 1.5).round().max(2.0);
            match shape {
                CursorShape::Beam => self.fill(x, y, t, m.cell_h, cursor_color),
                CursorShape::Underline => self.fill(x, y + m.cell_h - t, m.cell_w, t, cursor_color),
                CursorShape::HollowBlock => self.outline(Rect::new(x, y, m.cell_w, m.cell_h), m.stroke, cursor_color),
                _ => {}
            }
            if composing {
                self.preedit(x, y, x0);
            }
        }
        self.scroll_mark(offset, term.history_size());
    }

    fn colors(&self, cell: &Cell, overrides: &alacritty_terminal::term::color::Colors) -> (Rgb, Rgb) {
        let p = self.view.palette;
        let mut fg = cell.fg;
        if self.view.config.terminal.bold_is_bright && cell.flags.contains(Flags::BOLD) {
            fg = match fg {
                Color::Named(n) if (n as usize) < 8 => Color::Indexed(n as u8 + 8),
                Color::Indexed(i) if i < 8 => Color::Indexed(i + 8),
                other => other,
            };
        }
        let (mut ink, mut bg) = (p.resolve(fg, overrides), p.resolve(cell.bg, overrides));
        if cell.flags.contains(Flags::DIM) {
            ink = palette::dim(ink);
        }
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut ink, &mut bg);
        }
        (ink, bg)
    }

    fn underline(&mut self, flags: Flags, x: f32, y: f32, w: f32, color: Rgb) {
        let m = self.fonts.metrics;
        let (y, t) = (y + m.underline, m.stroke);
        if flags.contains(Flags::UNDERCURL) {
            let h = (t * 5.0).max(5.0);
            let top = y + t / 2.0 - h / 2.0;
            for i in 0..(w / m.cell_w).round() as usize {
                self.shape(CURL, Rect::new(x + i as f32 * m.cell_w, top, m.cell_w, h), color, 1.0);
            }
        } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
            self.fill(x, y - t, w, t, color);
            self.fill(x, y + t, w, t, color);
        } else if flags.intersects(Flags::DOTTED_UNDERLINE | Flags::DASHED_UNDERLINE) {
            let marks = if flags.contains(Flags::DOTTED_UNDERLINE) { (w / (t * 3.0)).round().max(2.0) } else { 2.0 };
            let step = w / marks;
            for i in 0..marks as usize {
                self.fill(x + i as f32 * step, y, step * 0.55, t, color);
            }
        } else if flags.contains(Flags::UNDERLINE) {
            self.fill(x, y, w, t, color);
        }
    }

    fn outline(&mut self, r: Rect, t: f32, color: Rgb) {
        self.fill(r.x, r.y, r.w, t, color);
        self.fill(r.x, r.y + r.h - t, r.w, t, color);
        self.fill(r.x, r.y + t, t, r.h - 2.0 * t, color);
        self.fill(r.x + r.w - t, r.y + t, t, r.h - 2.0 * t, color);
    }

    /// Text an input method is still composing.
    fn preedit(&mut self, x: f32, y: f32, left: f32) {
        let m = self.fonts.metrics;
        let text = self.view.preedit;
        let w = m.cell_w * text.chars().filter_map(|c| c.width()).sum::<usize>() as f32;
        let right = left + self.view.layout.cols as f32 * m.cell_w;
        let mut x = x.min(right - w).max(left);
        self.fill(x, y, w, m.cell_h, palette::STEEL);
        self.fill(x, y + m.underline, w, m.stroke, palette::LAMP);
        for c in text.chars() {
            if let Some(g) = self.fonts.glyph(c, Face::Body { bold: false, italic: false }) {
                self.glyph(&g, x, y + m.baseline, palette::LAMP, 1.0);
            }
            x += m.cell_w * c.width().unwrap_or(0) as f32;
        }
    }

    /// How far back the scrollback is, down the right of the glass.
    fn scroll_mark(&mut self, offset: usize, history: usize) {
        if offset == 0 || history == 0 {
            return;
        }
        let l = self.view.layout;
        let (t, s) = (l.text.scaled(self.s), l.scale * self.s);
        let rows = l.rows as f32;
        let total = history as f32 + rows;
        let h = (t.h * rows / total).max(12.0 * s);
        let y = t.y + (t.h - h) * (1.0 - offset as f32 / history as f32);
        let x = t.x + t.w + 3.0 * s;
        self.fill(x, t.y, 2.0 * s, t.h, palette::PHOSPHOR_LO);
        self.fill(x, y, 2.0 * s, h, palette::PHOSPHOR_HI);
    }

    // ---- the furniture -----------------------------------------------------

    /// Stencilled text centred on `y`, with whatever is wrong with it just
    /// now. Returns its undamaged width, so a fault never moves a neighbour.
    #[allow(clippy::too_many_arguments)]
    fn label(
        &mut self,
        which: Option<Label>,
        text: &str,
        x: f32,
        y: f32,
        face: Face,
        tracking: f32,
        color: Rgb,
    ) -> f32 {
        let unit = self.view.layout.scale * self.s;
        let tracking = tracking * unit;
        let width = self.fonts.width(text, face, tracking);
        let (mut dx, mut a, mut color, mut text) = (0.0, 1.0, color, text.to_string());
        for fault in self.view.faults.iter().filter(|f| Some(f.label) == which) {
            match fault.damage {
                Damage::Displace(by) => dx += by * unit,
                Damage::Corrupt { share, seed } => text = corrupted(&text, share, seed),
                Damage::Dropout(by) => a *= 1.0 - by,
                Damage::Surge => color = palette::PHOSPHOR_HI,
            }
        }
        // Capitals are about 0.7 of the size; centre those rather than the em.
        let cap = self.fonts.glyph('E', face).map_or(0.0, |g| g.top);
        let (mut pen, baseline) = (x + dx, (y + cap / 2.0).round());
        for c in text.chars() {
            if let Some(g) = self.fonts.glyph(c, face) {
                self.glyph(&g, pen.round(), baseline, color, a);
                pen += g.advance + tracking;
            }
        }
        width
    }

    fn status(&mut self) -> Hits {
        let view = self.view;
        let l = view.layout;
        let mut hits = Hits::default();
        if l.status.h <= 0.0 {
            return hits;
        }
        let u = l.scale * self.s;
        let r = l.status.scaled(self.s);
        let mid = r.y + r.h / 2.0;
        let face = Face::Label;
        self.fill(r.x, r.y, r.w, r.h, palette::hex(0x0b0d0e));
        self.fill(r.x, r.y + r.h - u, r.w, u, palette::EDGE);

        let lamp = if view.alarm || view.ended {
            palette::ALARM
        } else if view.focused {
            palette::PHOSPHOR_HI
        } else {
            palette::PHOSPHOR_LO
        };
        let d = 7.0 * u;
        let mut x = r.x + 13.0 * u;
        self.shape(LAMP, Rect::new(x, mid - d / 2.0, d, d), lamp, 1.0);
        x += d + 9.0 * u;
        x += self.label(Some(Label::Name), "DYSTERM", x, mid, face, 1.9, palette::PHOSPHOR_HI);
        let wide = l.width / l.scale;
        if wide >= 620.0 {
            x += 7.0 * u;
            x += self.label(None, "//", x, mid, face, 1.9, palette::FAINT) + 7.0 * u;
            let (state, color) =
                if view.ended { ("NO SIGNAL", palette::ALARM) } else { ("RUNNING", palette::PHOSPHOR) };
            x += self.label(Some(Label::State), state, x, mid, face, 1.9, color);
        }

        let mut right = r.x + r.w - 13.0 * u;
        if wide >= 460.0 {
            let level = view.config.level();
            let name = if view.still { "HELD STILL" } else { level.name() };
            let text = if wide >= 760.0 { format!("{:02} {name}", level.get()) } else { format!("{:02}", level.get()) };
            let w = self.fonts.width(&text, face, 1.4 * u);
            right -= w;
            let hot = !view.still && level.get() >= 8;
            let color = if hot { palette::LAMP } else { palette::DIM };
            self.label(Some(Label::Dial), &text, right, mid, face, 1.4, color);
            hits.dial = Some(Rect::new(right - 6.0 * u, r.y, w + 12.0 * u, r.h).scaled(1.0 / self.s));
            right -= 14.0 * u;
        }

        // The tabs are steel keys, and the live one is lit.
        let left = x + 14.0 * u;
        let n = view.tabs.len() as f32;
        let each = ((right - left) / n).min(190.0 * u).floor();
        if each < 24.0 * u {
            return hits;
        }
        for (i, tab) in view.tabs.iter().enumerate() {
            let key = Rect::new(left + each * i as f32, r.y + 3.0 * u, each - 4.0 * u, r.h - 7.0 * u);
            let (top, body, ink) = if tab.active {
                (palette::PHOSPHOR, palette::hex(0x0d1a11), palette::PHOSPHOR_HI)
            } else if tab.rang {
                (palette::LAMP, palette::STEEL, palette::LAMP)
            } else {
                (palette::EDGE, palette::STEEL, palette::DIM)
            };
            self.fill(key.x, key.y, key.w, key.h, body);
            self.fill(key.x, key.y, key.w, u, top);
            self.fill(key.x, key.y + key.h - u, key.w, u, palette::BLACK);
            let text = format!("{} {}", i + 1, tab.title.to_uppercase());
            let text = self.fit(&text, face, u, key.w - 14.0 * u);
            self.label(None, &text, key.x + 7.0 * u, key.y + key.h / 2.0, face, 1.0, ink);
            hits.tabs.push(key.scaled(1.0 / self.s));
        }
        hits
    }

    /// Shorten text to fit, marking the cut.
    fn fit(&mut self, text: &str, face: Face, tracking: f32, room: f32) -> String {
        if self.fonts.width(text, face, tracking) <= room {
            return text.to_string();
        }
        let dots = self.fonts.width("…", face, tracking);
        let (mut out, mut used) = (String::new(), dots);
        for c in text.chars() {
            used += self.fonts.glyph(c, face).map_or(0.0, |g| g.advance) + tracking;
            if used > room {
                break;
            }
            out.push(c);
        }
        out.push('…');
        out
    }

    fn plant(&mut self) {
        let view = self.view;
        let l = view.layout;
        if l.plant.h <= 0.0 {
            return;
        }
        let u = l.scale * self.s;
        let r = l.plant.scaled(self.s);
        let mid = r.y + r.h / 2.0;
        self.fill(r.x, r.y, r.w, r.h, palette::hex(0x060708));
        self.fill(r.x, r.y, r.w, u, palette::PHOSPHOR_LO);
        let edge = 13.0 * u;
        let room = r.w - 2.0 * edge;
        let used = self.fonts.width(view.plant, Face::Machine, 1.5 * u);
        if used <= room {
            self.label(Some(Label::Plant), view.plant, r.x + edge, mid, Face::Machine, 1.5, palette::PHOSPHOR);
        }
        let used = if used <= room { used } else { 0.0 };
        let runes = self.fit(view.runes, Face::Machine, 2.0 * u, room - used - 24.0 * u);
        if runes != "…" {
            let w = self.fonts.width(&runes, Face::Machine, 2.0 * u);
            self.label(Some(Label::Runes), &runes, r.x + r.w - edge - w, mid, Face::Machine, 2.0, palette::FAINT);
        }
    }

    // ---- the service panel -------------------------------------------------

    fn panel(&mut self, panel: &Panel) {
        let view = self.view;
        let m = self.fonts.metrics;
        let (w, h) = (m.cell_w, m.cell_h);
        let (cols, rows) = (44usize.min(view.layout.cols), panel::ITEMS.len() + 5);
        let t = view.layout.text.scaled(self.s);
        // On a screen too short for all of it, keep the selected line in view.
        let fits = rows.min(view.layout.rows);
        let visible = fits.saturating_sub(5).max(1).min(panel::ITEMS.len());
        let first = panel.selected.saturating_sub(visible - 1).min(panel::ITEMS.len() - visible);
        let box_w = cols as f32 * w;
        let box_h = (visible + 5) as f32 * h;
        let x = (t.x + (t.w - box_w) / 2.0).round();
        let y = (t.y + (t.h - box_h) / 2.0).max(t.y).round();

        self.fill(x - w, y - h / 2.0, box_w + 2.0 * w, box_h, palette::hex(0x0b0d0e));
        self.outline(Rect::new(x - w, y - h / 2.0, box_w + 2.0 * w, box_h), m.stroke, palette::PHOSPHOR_LO);
        self.fill(x - w, y - h / 2.0, box_w + 2.0 * w, m.stroke * 3.0, palette::HAZARD);

        let plain = Face::Body { bold: false, italic: false };
        let bold = Face::Body { bold: true, italic: false };
        let at = |row: usize| y + row as f32 * h;
        self.cells("SERVICE PANEL", x, at(0), bold, palette::PHOSPHOR_HI, cols);
        let state = if view.still { "HELD STILL" } else { view.config.level().name() };
        let state_x = x + (cols.saturating_sub(state.chars().count())) as f32 * w;
        if cols >= 40 {
            self.cells(state, state_x, at(0), plain, palette::DIM, cols);
        }

        for (line, i) in (first..first + visible).enumerate() {
            let (item, name) = panel::ITEMS[i];
            let (row, on) = (at(line + 2), i == panel.selected);
            if on {
                self.fill(x - w / 2.0, row, box_w + w, h, palette::PHOSPHOR_LO);
            }
            let ink = if on { palette::PHOSPHOR_HI } else { palette::DIM };
            self.cells(name, x, row, if on { bold } else { plain }, ink, cols);
            let meter = x + 17.0 * w;
            match panel::value(view.config, view.still, item) {
                Value::Meter(v, text) => {
                    const SEGMENTS: usize = 20;
                    let lit = (v.clamp(0.0, 1.0) * SEGMENTS as f32).round() as usize;
                    for s in 0..SEGMENTS {
                        let color = if s < lit { palette::PHOSPHOR } else { palette::EDGE };
                        self.fill(meter + s as f32 * w, row + h * 0.25, (w * 0.6).round(), (h * 0.5).round(), color);
                    }
                    self.cells(&text, meter + 22.0 * w, row, plain, ink, cols.saturating_sub(39));
                }
                Value::Switch(v) => {
                    let (text, color) = if v { ("ON", palette::PHOSPHOR_HI) } else { ("OFF", palette::FAINT) };
                    self.cells(text, meter, row, bold, color, cols);
                }
            }
        }
        let foot = panel.message.as_deref().unwrap_or("ARROWS adjust  S save  R reset  ESC close");
        let color = if panel.message.is_some() { palette::LAMP } else { palette::FAINT };
        self.cells(foot, x, at(visible + 3), plain, color, cols);
    }

    /// Text on the character grid, cut at `max` cells.
    fn cells(&mut self, text: &str, x: f32, y: f32, face: Face, color: Rgb, max: usize) {
        let m = self.fonts.metrics;
        for (i, c) in text.chars().take(max).enumerate() {
            if let Some(g) = self.fonts.glyph(c, face) {
                self.glyph(&g, x + i as f32 * m.cell_w, y + m.baseline, color, 1.0);
            }
        }
    }
}
