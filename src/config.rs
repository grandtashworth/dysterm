//! The config file, `dysterm.toml`.

use std::path::{Path, PathBuf};

use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use serde::Deserialize;

use crate::dial::Level;
use crate::palette::{Palette, hex};

/// Written by `dysterm --print-config`, and checked by a test against the
/// defaults below so the two cannot drift apart.
pub const EXAMPLE: &str = include_str!("../packaging/dysterm.toml");

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub signal: Signal,
    pub tube: Tube,
    pub font: Font,
    pub housing: Housing,
    pub terminal: Terminal,
    pub colors: Colors,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Signal {
    level: i64,
    /// `None` follows the desktop's reduced-motion setting.
    pub still: Option<bool>,
    pub fps: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tube {
    pub curvature: f32,
    pub bloom: f32,
    pub scanlines: f32,
    pub afterglow: f32,
    pub grain: f32,
    pub convergence: f32,
    pub vignette: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Font {
    pub family: String,
    pub size: f32,
    pub line_height: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Housing {
    pub frame: bool,
    pub status: bool,
    pub plant: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Terminal {
    pub shell: Vec<String>,
    pub scrollback: usize,
    pub cursor: Cursor,
    pub blink: bool,
    pub copy_on_select: bool,
    pub bold_is_bright: bool,
    pub editor: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cursor {
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub cursor: Option<String>,
    pub selection: Option<String>,
    pub ansi: Option<Vec<String>>,
}

impl Default for Signal {
    fn default() -> Self {
        Self { level: Level::default().get() as i64, still: None, fps: 30 }
    }
}

impl Default for Tube {
    fn default() -> Self {
        Self {
            curvature: 0.35,
            bloom: 0.5,
            scanlines: 0.4,
            afterglow: 0.35,
            grain: 0.3,
            convergence: 0.25,
            vignette: 0.5,
        }
    }
}

impl Default for Font {
    fn default() -> Self {
        Self { family: String::new(), size: 13.0, line_height: 1.0 }
    }
}

impl Default for Housing {
    fn default() -> Self {
        Self { frame: true, status: true, plant: true }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            shell: Vec::new(),
            scrollback: 10_000,
            cursor: Cursor::Block,
            blink: true,
            copy_on_select: true,
            bold_is_bright: false,
            editor: Vec::new(),
        }
    }
}

impl Cursor {
    pub fn shape(self) -> CursorShape {
        match self {
            Cursor::Block => CursorShape::Block,
            Cursor::Beam => CursorShape::Beam,
            Cursor::Underline => CursorShape::Underline,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
        Some(base.join("dysterm/dysterm.toml"))
    }

    /// Read a config file. A missing file means the defaults.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        c.palette()?;
        c.clamp();
        Ok(c)
    }

    /// Bring numbers into the range the renderer can draw.
    fn clamp(&mut self) {
        let t = &mut self.tube;
        for v in [
            &mut t.curvature,
            &mut t.bloom,
            &mut t.scanlines,
            &mut t.afterglow,
            &mut t.grain,
            &mut t.convergence,
            &mut t.vignette,
        ] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        }
        self.font.size = clamp_size(self.font.size);
        let lh = self.font.line_height;
        self.font.line_height = if lh.is_finite() { lh.clamp(0.8, 2.0) } else { 1.0 };
        self.signal.fps = self.signal.fps.clamp(5, 240);
        self.signal.level = self.level().get() as i64;
    }

    pub fn level(&self) -> Level {
        Level::new(self.signal.level)
    }

    pub fn set_level(&mut self, level: Level) {
        self.signal.level = level.get() as i64;
    }

    pub fn palette(&self) -> Result<Palette, String> {
        let mut p = Palette::default();
        let c = &self.colors;
        for (slot, value) in [
            (&mut p.foreground, &c.foreground),
            (&mut p.background, &c.background),
            (&mut p.cursor, &c.cursor),
            (&mut p.selection, &c.selection),
        ] {
            if let Some(v) = value {
                *slot = parse_color(v)?;
            }
        }
        if let Some(ansi) = &c.ansi {
            if ansi.len() != 16 {
                return Err(format!("colors.ansi needs 16 colours, found {}", ansi.len()));
            }
            for (slot, v) in p.ansi.iter_mut().zip(ansi) {
                *slot = parse_color(v)?;
            }
        }
        Ok(p)
    }
}

pub fn clamp_size(size: f32) -> f32 {
    if size.is_finite() { size.clamp(5.0, 72.0) } else { Font::default().size }
}

fn parse_color(s: &str) -> Result<Rgb, String> {
    let digits = s.strip_prefix('#').unwrap_or(s);
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        if let Ok(v) = u32::from_str_radix(digits, 16) {
            return Ok(hex(v));
        }
    }
    Err(format!("`{s}` is not a colour; use \"#rrggbb\""))
}

/// Write the settings the service panel can change back into the user's file,
/// leaving their comments and everything else as they were.
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let updated = merge(&text, config)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Write beside the file and rename, so an interrupted save cannot leave a
    // half-written config. Follow a symlink first so it is not replaced.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temp = target.with_extension("toml.new");
    std::fs::write(&temp, updated).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &target).map_err(|e| e.to_string())
}

fn merge(text: &str, c: &Config) -> Result<String, String> {
    use toml_edit::{DocumentMut, Item, Table, Value};
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let mut put = |section: &str, key: &str, value: Value| {
        let table = doc.entry(section).or_insert(Item::Table(Table::new()));
        let Some(table) = table.as_table_like_mut() else { return };
        match table.get_mut(key).and_then(Item::as_value_mut) {
            // Keep the spacing and any comment after the value.
            Some(old) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(key, Item::Value(value));
            }
        }
    };
    // Two decimals, so 0.35 is not written as 0.3499999940395355.
    let num = |v: f32| Value::from((v as f64 * 100.0).round() / 100.0);
    put("signal", "level", c.signal.level.into());
    if let Some(still) = c.signal.still {
        put("signal", "still", still.into());
    }
    put("tube", "curvature", num(c.tube.curvature));
    put("tube", "bloom", num(c.tube.bloom));
    put("tube", "scanlines", num(c.tube.scanlines));
    put("tube", "afterglow", num(c.tube.afterglow));
    put("tube", "grain", num(c.tube.grain));
    put("tube", "convergence", num(c.tube.convergence));
    put("tube", "vignette", num(c.tube.vignette));
    put("font", "size", num(c.font.size));
    put("housing", "frame", c.housing.frame.into());
    put("housing", "status", c.housing.status.into());
    put("housing", "plant", c.housing.plant.into());
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_file_is_the_defaults() {
        assert_eq!(Config::parse(EXAMPLE).unwrap(), Config::default());
    }

    #[test]
    fn empty_file_is_the_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn mistakes_are_reported_not_ignored() {
        assert!(Config::parse("[signal]\nlevle = 3").unwrap_err().contains("levle"));
        assert!(Config::parse("[colors]\ncursor = \"green\"").unwrap_err().contains("green"));
        assert!(Config::parse("[colors]\nansi = [\"#000000\"]").unwrap_err().contains("16"));
        // Multi-byte text must not panic the hex parser.
        assert!(Config::parse("[colors]\ncursor = \"#žž11\"").is_err());
    }

    #[test]
    fn numbers_are_brought_into_range() {
        let c = Config::parse("[signal]\nlevel = 99\nfps = 0\n[tube]\nbloom = 7.0\ngrain = nan\n[font]\nsize = 0.0")
            .unwrap();
        assert_eq!(c.level().get(), 10);
        assert_eq!(c.signal.fps, 5);
        assert_eq!((c.tube.bloom, c.tube.grain, c.font.size), (1.0, 0.0, 5.0));
    }

    #[test]
    fn saving_keeps_comments_and_other_settings() {
        let mine = "# my terminal\n[signal]\nlevel = 2 # quiet\n\n[terminal]\nscrollback = 500\n";
        let mut c = Config::parse(mine).unwrap();
        c.set_level(Level::new(7));
        c.tube.bloom = 0.35;
        let out = merge(mine, &c).unwrap();
        assert!(out.contains("# my terminal") && out.contains("level = 7 # quiet"), "{out}");
        assert!(out.contains("scrollback = 500") && out.contains("bloom = 0.35"), "{out}");
        assert_eq!(Config::parse(&out).unwrap(), c);
    }

    #[test]
    fn save_creates_the_file_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("dysterm-test-{}", std::process::id()));
        let path = dir.join("nested/dysterm.toml");
        let mut c = Config::default();
        c.set_level(Level::new(9));
        save(&path, &c).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
