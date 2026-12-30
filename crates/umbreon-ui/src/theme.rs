//! Which colours everything is drawn with, and where they come from: Noctalia's own palettes, those people share, or the
//! wallpaper. Same names, same files and same order as there.
use crate::json::Json;
use crate::style::{Palette, blend};
use alloc::string::String;
use alloc::vec::Vec;

pub mod builtin;
pub mod hue;
pub mod taken;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Dark,
    Light,
    /// Light by day, dark by night.
    Auto,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    Builtin,
    Wallpaper,
    #[default]
    Community,
}

pub const MODES: [&str; 3] = ["dark", "light", "auto"];
pub const SOURCES: [&str; 3] = ["builtin", "wallpaper", "community"];
/// How colours are taken from a wallpaper: key, name.
pub const SCHEMES: [(&str, &str); 10] = [
    ("m3-content", "M3 Content"),
    ("m3-tonal-spot", "M3 Tonal Spot"),
    ("m3-fruit-salad", "M3 Fruit Salad"),
    ("m3-rainbow", "M3 Rainbow"),
    ("m3-monochrome", "M3 Monochrome"),
    ("vibrant", "Vibrant"),
    ("faithful", "Faithful"),
    ("soft", "Soft"),
    ("dysfunctional", "Dysfunctional"),
    ("muted", "Muted"),
];
/// What a new installation looks like.
pub const FIRST: &str = "Tokyo Night Moon";

impl Mode {
    pub fn from(n: usize) -> Mode {
        [Mode::Dark, Mode::Light, Mode::Auto][n.min(2)]
    }
    pub fn named(s: &str) -> Option<Mode> {
        MODES.iter().position(|m| *m == s).map(Mode::from)
    }
    pub fn light(self, day: bool) -> bool {
        self == Mode::Light || self == Mode::Auto && day
    }
}

impl Source {
    pub fn from(n: usize) -> Source {
        [Source::Builtin, Source::Wallpaper, Source::Community][n.min(2)]
    }
    pub fn named(s: &str) -> Option<Source> {
        SOURCES.iter().position(|m| *m == s).map(Source::from)
    }
}

/// A choice of colours. The names not in use are kept, for when their source is chosen again.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub source: Source,
    /// By source.
    pub names: [String; 3],
}

impl Default for Theme {
    fn default() -> Theme {
        Theme { mode: Mode::Dark, source: Source::Community, names: ["Noctalia".into(), "m3-content".into(), FIRST.into()] }
    }
}

impl Theme {
    pub fn name(&self) -> &str {
        &self.names[self.source as usize]
    }
}

/// A palette people share, as the catalogue describes it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Listed {
    pub name: String,
    /// Its family: "Catppuccin".
    pub base: String,
    pub md5: String,
    pub dark: Dots,
    pub light: Dots,
}

/// A palette in four dots and what is behind them.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Dots {
    pub under: Option<u32>,
    pub dots: Vec<u32>,
}

/// "#7a88cf"
pub fn hex(s: &str) -> Option<u32> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() == 6 { u32::from_str_radix(s, 16).ok() } else { None }
}

/// The catalogue, by name.
pub fn catalogue(file: &str) -> Vec<Listed> {
    let Some(j) = Json::read(file) else { return Vec::new() };
    let all = j.get("palettes").unwrap_or(&j).list();
    let dots = |j: &Json, mode: &str| {
        let Some(m) = j.get(mode) else { return Dots::default() };
        Dots { under: hex(m.string("surface")), dots: ["primary", "secondary", "tertiary", "error"].iter().filter_map(|k| hex(m.string(k))).collect() }
    };
    let mut v: Vec<Listed> = all
        .iter()
        .map(|j| Listed {
            name: j.text().unwrap_or(j.string("name")).into(),
            base: j.string("base").trim().into(),
            md5: j.string("md5").into(),
            dark: dots(j, "dark"),
            light: dots(j, "light"),
        })
        .filter(|l| !l.name.is_empty())
        .collect();
    v.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    v.dedup_by(|a, b| a.name == b.name);
    v
}

/// The colours a palette file gives, by its names and by those older files use.
const ROLES: [(&str, &str); 15] = [
    ("primary", "primary"),
    ("on_primary", "onPrimary"),
    ("secondary", "secondary"),
    ("on_secondary", "onSecondary"),
    ("tertiary", "tertiary"),
    ("on_tertiary", "onTertiary"),
    ("error", "error"),
    ("on_error", "onError"),
    ("surface", "surface"),
    ("on_surface", "onSurface"),
    ("surface_container", "surfaceVariant"),
    ("on_surface_variant", "onSurfaceVariant"),
    ("outline_variant", "outline"),
    ("hover", "hover"),
    ("on_hover", "onHover"),
];

/// The colours of a palette file. Those it lacks are black.
pub fn palette(file: &str, light: bool) -> Option<Palette> {
    let j = Json::read(file)?;
    let version = j.get("version").map_or(Some(1.0), Json::number)?;
    if !(1.0..=2.0).contains(&version) {
        return None;
    }
    let dark = j.get("dark").filter(|m| matches!(m, Json::Table(_)))?;
    let m = if light { j.get("light").filter(|m| matches!(m, Json::Table(_))).unwrap_or(dark) } else { dark };
    let v = ROLES.map(|(now, old)| {
        let s = if version >= 2.0 {
            m.string(now)
        } else {
            // "mOnPrimary", else "onPrimary".
            let mut long = String::from("m");
            long.extend(old.chars().take(1).flat_map(char::to_uppercase));
            long.push_str(&old[1..]);
            m.get(&long).and_then(Json::text).unwrap_or(m.string(old))
        };
        hex(s).unwrap_or(0)
    });
    Some(Palette::roles(&v))
}

pub fn builtin(name: &str, light: bool) -> Palette {
    let all = &builtin::ALL;
    let p = all.iter().find(|p| p.0 == name).or_else(|| all.iter().find(|p| p.0 == "Noctalia")).unwrap_or(&all[0]);
    Palette::roles(if light { &p.2 } else { &p.1 })
}

/// A built-in one in four dots.
pub fn dots(name: &str, light: bool) -> Dots {
    let p = builtin(name, light);
    Dots { under: Some(p.surface), dots: [p.primary, p.secondary, p.tertiary, p.error].into() }
}

/// On the way from one to the other.
/// Dark surfaces taken down until the lowest is black, the others by as much.
pub fn black(p: &Palette) -> Palette {
    let by = hue::Hct::of(p.surface).tone;
    let lower = |c: u32| {
        let h = hue::Hct::of(c);
        hue::solve(h.hue, h.chroma, (h.tone - by).max(0.0))
    };
    Palette { surface: lower(p.surface), surface_container: lower(p.surface_container), ..*p }.derive()
}

pub fn between(a: &Palette, b: &Palette, t: f32) -> Palette {
    let (x, y) = (a.all(), b.all());
    Palette::from_all(core::array::from_fn(|i| blend(x[i], y[i], t)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::TOKYO_NIGHT_MOON;

    const NEW: &str = r##"{ "version": 2, "base": "Tokyo Night", "dark": { "primary": "#7a88cf", "on_primary": "#1f2335",
        "secondary": "#d7729f", "on_secondary": "#1f2335", "tertiary": "#9cd58a", "on_tertiary": "#1f2335", "error": "#f7768e",
        "on_error": "#1f2335", "surface": "#1f2335", "on_surface": "#a9b1d6", "surface_container": "#2c314a",
        "on_surface_variant": "#c0caf5", "outline_variant": "#4b517a", "hover": "#9cd58a", "on_hover": "#1f2335", "terminal": {} } }"##;

    #[test]
    fn pure_black() {
        let p = black(&crate::style::TOKYO_NIGHT_MOON.derive());
        assert_eq!((p.surface, p.primary, p.on_surface), (0, crate::style::TOKYO_NIGHT_MOON.primary, crate::style::TOKYO_NIGHT_MOON.on_surface));
        let light = |c: u32| hue::Hct::of(c).tone;
        assert!(light(p.surface_container) > 2.0 && light(p.surface_container) < light(crate::style::TOKYO_NIGHT_MOON.surface_container));
    }

    #[test]
    fn files() {
        assert_eq!(palette(NEW, false), Some(TOKYO_NIGHT_MOON.derive()));
        // Without a light side it stays dark.
        assert_eq!(palette(NEW, true), palette(NEW, false));
        let old = r##"{"dark":{"mPrimary":"#010203","onPrimary":"#040506","mSurface":"#0a0b0c","mSurfaceVariant":"#0d0e0f","mOutline":"#112233","mOutlineVariant":"#ffffff"}}"##;
        let p = palette(old, false).unwrap();
        assert_eq!((p.primary, p.on_primary, p.surface_container, p.outline_variant), (0x010203, 0x040506, 0x0d0e0f, 0x112233));
        assert_eq!(palette(r#"{"version":3,"dark":{}}"#, false), None);
        assert_eq!(palette("nonsense", false), None);
    }

    #[test]
    fn lists() {
        let l = catalogue(r##"[{"name":"B","md5":"x","base":" Fam ","dark":{"primary":"#010101","surface":"#020202"}},{"name":"A"},{"name":"A"},"C",{}]"##);
        assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert_eq!((l[1].base.as_str(), &l[1].dark), ("Fam", &Dots { under: Some(0x020202), dots: [0x010101].into() }));
        let (a, b) = (builtin("Nord", false), builtin("Nord", true));
        assert_eq!((between(&a, &b, 0.0), between(&a, &b, 1.0)), (a, b));
        assert_eq!(builtin("?", false), builtin("Noctalia", false));
    }
}
