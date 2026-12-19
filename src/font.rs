//! Fonts, glyph rasterising and the glyph atlas.

use std::collections::HashMap;
use std::sync::Arc;

use fontdb::{Database, Family, Query, Stretch, Style, Weight};
use swash::scale::{Render, ScaleContext, Source, StrikeWith, image::Content};
use swash::zeno::Format;
use swash::{CacheKey, FontRef};
use unicode_width::UnicodeWidthChar;

use crate::boxdraw;

/// Side of the square atlas texture.
pub const ATLAS: u32 = 2048;

/// Which typeface a piece of text is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// The terminal grid.
    Body { bold: bool, italic: bool },
    /// Stencilled labels on the status rack.
    Label,
    /// The machine's own voice, along the foot.
    Machine,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    /// Position and size in the atlas, in pixels.
    pub uv: [u32; 4],
    /// Offset of the image from the pen: right, and up from the baseline.
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub advance: f32,
    /// Carries its own colours, like an emoji.
    pub color: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub cell_w: f32,
    pub cell_h: f32,
    /// Baseline, down from the top of the cell.
    pub baseline: f32,
    /// Top of the underline, down from the top of the cell.
    pub underline: f32,
    pub strikeout: f32,
    pub stroke: f32,
}

/// Pixels waiting to be copied to the atlas texture.
pub struct Upload {
    pub rect: [u32; 4],
    pub rgba: Vec<u8>,
}

#[derive(Clone)]
struct FontData {
    bytes: Bytes,
    index: usize,
    key: CacheKey,
}

#[derive(Clone)]
enum Bytes {
    Static(&'static [u8]),
    Shared(Arc<Vec<u8>>),
}

impl FontData {
    fn bundled(bytes: &'static [u8]) -> Self {
        Self { bytes: Bytes::Static(bytes), index: 0, key: CacheKey::new() }
    }

    fn font(&self) -> Option<FontRef<'_>> {
        let data = match &self.bytes {
            Bytes::Static(b) => b,
            Bytes::Shared(b) => b.as_slice(),
        };
        let mut font = FontRef::from_index(data, self.index)?;
        // A stable key lets the scaler reuse its cache between calls.
        font.key = self.key;
        Some(font)
    }

    fn has(&self, c: char) -> bool {
        self.font().is_some_and(|f| f.charmap().map(c) != 0)
    }
}

const PLEX: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Italic.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-BoldItalic.ttf"),
];
const VT323: &[u8] = include_bytes!("../assets/fonts/VT323-Regular.ttf");
const RUNIC: &[u8] = include_bytes!("../assets/fonts/NotoSansRunic-Regular.ttf");

pub struct Fonts {
    body: [FontData; 4],
    label: FontData,
    machine: FontData,
    /// Faces found for characters the main ones lack, in the order found.
    extra: Vec<FontData>,
    chosen: HashMap<char, Option<usize>>,
    system: Option<Database>,
    context: ScaleContext,
    glyphs: HashMap<(char, Face), Option<Glyph>>,
    atlas: Shelves,
    uploads: Vec<Upload>,
    px: f32,
    label_px: f32,
    machine_px: f32,
    pub metrics: Metrics,
}

impl Fonts {
    /// `family` empty means the built-in face. Returns a warning if a named
    /// family is not installed.
    pub fn new(family: &str) -> (Self, Option<String>) {
        let mut fonts = Self {
            body: PLEX.map(FontData::bundled),
            label: FontData::bundled(PLEX[1]),
            machine: FontData::bundled(VT323),
            extra: vec![FontData::bundled(RUNIC), FontData::bundled(PLEX[0])],
            chosen: HashMap::new(),
            system: None,
            context: ScaleContext::new(),
            glyphs: HashMap::new(),
            atlas: Shelves::default(),
            uploads: Vec::new(),
            px: 0.0,
            label_px: 0.0,
            machine_px: 0.0,
            metrics: Metrics { cell_w: 1.0, cell_h: 1.0, baseline: 1.0, underline: 1.0, strikeout: 1.0, stroke: 1.0 },
        };
        let warning = fonts.use_family(family);
        (fonts, warning)
    }

    fn use_family(&mut self, family: &str) -> Option<String> {
        if family.is_empty() {
            return None;
        }
        let db = self.system.get_or_insert_with(load_system);
        let find = |bold: bool, italic: bool| {
            let id = db.query(&Query {
                families: &[Family::Name(family)],
                weight: if bold { Weight::BOLD } else { Weight::NORMAL },
                stretch: Stretch::Normal,
                style: if italic { Style::Italic } else { Style::Normal },
            })?;
            read_face(db, id)
        };
        let Some(regular) = find(false, false) else {
            return Some(format!("font \"{family}\" is not installed; using the built-in face"));
        };
        let or = |f: Option<FontData>| f.unwrap_or_else(|| regular.clone());
        self.body = [regular.clone(), or(find(true, false)), or(find(false, true)), or(find(true, true))];
        None
    }

    /// Set sizes in pixels. Forgets every glyph if they changed.
    pub fn set_size(&mut self, px: f32, line_height: f32, scale: f32) {
        let (label_px, machine_px) = (10.5 * scale, 16.0 * scale);
        let metrics = self.measure(px, line_height);
        if (px, label_px, machine_px) == (self.px, self.label_px, self.machine_px) && metrics == self.metrics {
            return;
        }
        (self.px, self.label_px, self.machine_px, self.metrics) = (px, label_px, machine_px, metrics);
        self.reset();
    }

    fn measure(&self, px: f32, line_height: f32) -> Metrics {
        let Some(font) = self.body[0].font() else { return self.metrics };
        let m = font.metrics(&[]).scale(px);
        let advance = font.glyph_metrics(&[]).scale(px).advance_width(font.charmap().map('0'));
        let natural = m.ascent + m.descent + m.leading;
        let cell_w = advance.round().max(1.0);
        let cell_h = (natural * line_height).round().max(1.0);
        let stroke = m.stroke_size.round().max(1.0);
        let baseline = ((cell_h - natural) / 2.0 + m.leading / 2.0 + m.ascent).round();
        // Keep underlines inside the cell: fonts often put them below it.
        let underline = (baseline - m.underline_offset).round().min(cell_h - stroke * 3.0).max(0.0);
        let strikeout = (baseline - m.strikeout_offset).round().clamp(0.0, cell_h - stroke);
        Metrics { cell_w, cell_h, baseline, underline, strikeout, stroke }
    }

    /// Empty the atlas. Everything on screen has to be drawn again after this.
    pub fn reset(&mut self) {
        self.glyphs.clear();
        self.atlas = Shelves::default();
        self.uploads.clear();
    }

    pub fn take_uploads(&mut self) -> Vec<Upload> {
        std::mem::take(&mut self.uploads)
    }

    /// Whether a glyph has failed to fit since the last reset.
    pub fn is_full(&self) -> bool {
        self.atlas.full
    }

    fn px(&self, face: Face) -> f32 {
        match face {
            Face::Body { .. } => self.px,
            Face::Label => self.label_px,
            Face::Machine => self.machine_px,
        }
    }

    pub fn glyph(&mut self, c: char, face: Face) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&(c, face)) {
            return *g;
        }
        let g = self.rasterise(c, face);
        // Not remembered when the atlas is full, so it is retried after a reset.
        if !self.atlas.full {
            self.glyphs.insert((c, face), g);
        }
        g
    }

    /// Width of a run of text, with `tracking` pixels between letters.
    pub fn width(&mut self, text: &str, face: Face, tracking: f32) -> f32 {
        text.chars().map(|c| self.glyph(c, face).map_or(0.0, |g| g.advance) + tracking).sum()
    }

    fn rasterise(&mut self, c: char, face: Face) -> Option<Glyph> {
        let in_grid = matches!(face, Face::Body { .. });
        let m = self.metrics;
        if in_grid {
            let (w, h) = (m.cell_w as usize, m.cell_h as usize);
            if let Some(mask) = boxdraw::draw(c, w, h, m.stroke) {
                let rgba = mask.iter().flat_map(|&a| [255, 255, 255, a]).collect();
                let uv = self.store(w as u32, h as u32, rgba)?;
                return Some(Glyph {
                    uv,
                    left: 0.0,
                    top: m.baseline,
                    width: w as f32,
                    height: h as f32,
                    advance: m.cell_w,
                    color: false,
                });
            }
        }

        let main = match face {
            Face::Body { bold, italic } => &self.body[bold as usize + 2 * italic as usize],
            Face::Label => &self.label,
            Face::Machine => &self.machine,
        };
        let (data, native) = if main.has(c) { (main.clone(), true) } else { (self.fallback(c)?, false) };

        let font = data.font()?;
        let id = font.charmap().map(c);
        let mut px = self.px(face);
        let mut advance = font.glyph_metrics(&[]).scale(px).advance_width(id);
        // A borrowed glyph is shrunk if it would spill out of its cells.
        let room = m.cell_w * c.width().unwrap_or(1).max(1) as f32;
        if in_grid && !native && advance > room * 1.05 {
            px *= room / advance;
            advance = room;
        }

        let mut scaler = self.context.builder(font).size(px).hint(false).build();
        let image = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
            Source::Bitmap(StrikeWith::BestFit),
        ])
        .format(Format::Alpha)
        .render(&mut scaler, id)?;

        let (w, h) = (image.placement.width, image.placement.height);
        let color = image.content == Content::Color;
        let blank = Glyph { uv: [0; 4], left: 0.0, top: 0.0, width: 0.0, height: 0.0, advance, color: false };
        if w == 0 || h == 0 {
            return Some(blank);
        }
        let rgba: Vec<u8> = if color {
            // Premultiplied, to match how quads are blended.
            image
                .data
                .chunks_exact(4)
                .flat_map(|p| {
                    let mul = |v: u8| (v as u16 * p[3] as u16 / 255) as u8;
                    [mul(p[0]), mul(p[1]), mul(p[2]), p[3]]
                })
                .collect()
        } else {
            image.data.iter().flat_map(|&a| [255, 255, 255, a]).collect()
        };
        if rgba.len() != (w * h * 4) as usize {
            return Some(blank);
        }
        let uv = self.store(w, h, rgba)?;

        let mut g = Glyph {
            uv,
            left: image.placement.left as f32,
            top: image.placement.top as f32,
            width: w as f32,
            height: h as f32,
            advance,
            color,
        };
        if color && in_grid {
            // Colour bitmaps come in fixed sizes: fit and centre them.
            let fit = (room / g.width).min(m.cell_h / g.height);
            g.width *= fit;
            g.height *= fit;
            g.left = (room - g.width) / 2.0;
            g.top = m.baseline - (m.cell_h - g.height) / 2.0;
        }
        Some(g)
    }

    fn store(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> Option<[u32; 4]> {
        let (x, y) = self.atlas.place(w, h)?;
        let rect = [x, y, w, h];
        self.uploads.push(Upload { rect, rgba });
        Some(rect)
    }

    /// A face that has this character, looking on the system as a last resort.
    fn fallback(&mut self, c: char) -> Option<FontData> {
        if let Some(known) = self.chosen.get(&c) {
            return known.map(|i| self.extra[i].clone());
        }
        let found = self.extra.iter().position(|f| f.has(c)).or_else(|| {
            let db = self.system.get_or_insert_with(load_system);
            let face = search_system(db, c)?;
            self.extra.push(face);
            Some(self.extra.len() - 1)
        });
        self.chosen.insert(c, found);
        found.map(|i| self.extra[i].clone())
    }
}

fn load_system() -> Database {
    let mut db = Database::new();
    db.load_system_fonts();
    db
}

fn read_face(db: &Database, id: fontdb::ID) -> Option<FontData> {
    let (bytes, index) = db.with_face_data(id, |data, index| (data.to_vec(), index))?;
    let face = FontData { bytes: Bytes::Shared(Arc::new(bytes)), index: index as usize, key: CacheKey::new() };
    face.font()?;
    Some(face)
}

fn search_system(db: &Database, c: char) -> Option<FontData> {
    let wants_color = matches!(c as u32, 0x1f000..=0x1faff | 0x2600..=0x27bf) && c.width() == Some(2);
    let rank = |f: &fontdb::FaceInfo| {
        let name = f.families.first().map_or("", |f| f.0.as_str());
        let emoji = name.contains("Emoji");
        (emoji != wants_color, !f.monospaced, f.style != Style::Normal, f.weight.0.abs_diff(400))
    };
    let mut faces: Vec<_> = db.faces().collect();
    faces.sort_by_key(|f| rank(f));
    let id = faces
        .iter()
        .find(|f| {
            db.with_face_data(f.id, |data, index| {
                FontRef::from_index(data, index as usize).is_some_and(|f| f.charmap().map(c) != 0)
            })
            .unwrap_or(false)
        })?
        .id;
    read_face(db, id)
}

/// Packs glyphs in rows, with a pixel between them so they do not bleed.
#[derive(Default)]
struct Shelves {
    x: u32,
    y: u32,
    row: u32,
    full: bool,
}

impl Shelves {
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let (w, h) = (w + 1, h + 1);
        // Too big for any atlas: skip it rather than reset forever.
        if w > ATLAS || h > ATLAS {
            return None;
        }
        if self.x + w > ATLAS {
            self.x = 0;
            self.y += self.row;
            self.row = 0;
        }
        if self.y + h > ATLAS {
            self.full = true;
            return None;
        }
        let at = (self.x, self.y);
        self.x += w;
        self.row = self.row.max(h);
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: Face = Face::Body { bold: false, italic: false };

    fn fonts() -> Fonts {
        let (mut f, warning) = Fonts::new("");
        assert!(warning.is_none());
        f.set_size(26.0, 1.0, 1.0);
        f
    }

    #[test]
    fn bundled_faces_cover_what_the_furniture_says() {
        let mut f = fonts();
        for c in crate::runes::transliterate("the quick brown fox jumps over the lazy dog").chars() {
            assert!(f.glyph(c, Face::Machine).is_some_and(|g| g.width > 0.0), "{c}");
        }
        // None of that needed the system's fonts.
        assert!(f.system.is_none());
    }

    #[test]
    fn letters_fit_their_cells() {
        let mut f = fonts();
        let m = f.metrics;
        for c in ('!'..='~').chain("čćžšđČĆŽŠĐ".chars()) {
            let g = f.glyph(c, BODY).unwrap();
            assert!(g.left >= -2.0 && g.left + g.width <= m.cell_w + 2.0, "{c}: {g:?}");
            let y = m.baseline - g.top;
            assert!(y >= -2.0 && y + g.height <= m.cell_h + 2.0, "{c}: {g:?} {m:?}");
        }
        assert!(m.underline + m.stroke <= m.cell_h && m.baseline < m.cell_h);
    }

    #[test]
    fn a_full_atlas_recovers() {
        let mut f = fonts();
        f.set_size(400.0, 1.0, 1.0);
        for c in '!'..='~' {
            f.glyph(c, BODY);
        }
        assert!(f.is_full());
        f.reset();
        assert!(!f.is_full() && f.glyph('a', BODY).is_some());
    }

    #[test]
    fn unknown_family_falls_back_with_a_warning() {
        let (mut f, warning) = Fonts::new("No Such Typeface 9000");
        assert!(warning.unwrap().contains("No Such Typeface 9000"));
        f.set_size(20.0, 1.0, 1.0);
        assert!(f.glyph('a', BODY).is_some());
    }

    #[test]
    fn packed_glyphs_do_not_overlap() {
        let mut s = Shelves::default();
        let mut used = std::collections::HashSet::new();
        for i in 0..400 {
            let (w, h) = (3 + i % 11, 5 + i % 7);
            let (x, y) = s.place(w, h).unwrap();
            for py in y..y + h {
                for px in x..x + w {
                    assert!(used.insert((px, py)));
                }
            }
        }
        assert!(s.place(ATLAS * 2, 4).is_none() && !s.full);
    }
}
