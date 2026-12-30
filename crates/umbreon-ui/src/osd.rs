//! The short note at the top of the screen when the volume or the brightness changes.
use crate::canvas::*;
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use crate::ui::*;
use alloc::format;
use alloc::string::String;

pub const WIDTH: f32 = 252.0;
pub const HEIGHT: f32 = 46.0;

/// Which side of the screen something is on: from -1, left or top, to 1, right or bottom.
pub fn side(place: &str) -> (i32, i32) {
    let x = if place.ends_with("left") { -1 } else if place.ends_with("right") { 1 } else { 0 };
    let y = if place.starts_with("top") { -1 } else if place.starts_with("bottom") { 1 } else { 0 };
    (x, y)
}

/// Where the note is.
pub fn place() -> (i32, i32) {
    if let prefs::Kind::Drop(o, _) = S::OsdPlace.entry().kind { side(o[prefs::pick(S::OsdPlace)].0) } else { (0, -1) }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    /// The setting that has it shown.
    pub of: S,
    pub icon: char,
    pub text: String,
    /// With a bar, filled this much.
    pub level: Option<f32>,
    /// Muted, off.
    pub dim: bool,
}

/// The speaker for this level.
pub fn speaker(level: f32, muted: bool) -> char {
    if muted || level < 0.005 { icons::VOLUME_MUTE } else if level < 0.4 { icons::VOLUME_LOW } else { icons::VOLUME_HIGH }
}

impl Note {
    pub fn volume(level: f32, muted: bool) -> Note {
        Note { of: S::OsdVolume, icon: speaker(level, muted), text: format!("{}%", round(level * 100.0) as i32), level: Some(level), dim: muted }
    }

    /// How bright a screen is.
    pub fn light(level: f32) -> Note {
        let icon = if level < 0.4 { icons::BRIGHTNESS_LOW } else { icons::BRIGHTNESS_HIGH };
        Note { of: S::OsdLight, icon, text: format!("{}%", round(level * 100.0) as i32), level: Some(level), dim: false }
    }

    /// Something that is on or off, or only a name.
    pub fn said(of: S, icon: char, text: &str, on: bool) -> Note {
        Note { of, icon, text: text.into(), level: None, dim: !on }
    }

    /// Whether it may be shown.
    pub fn wanted(&self) -> bool {
        prefs::on(S::Osd) && prefs::on(self.of)
    }

    /// `shown`: how much of it, while it opens. The card grows from the side of the screen it is on, what is in it stays.
    pub fn draw(&self, u: &mut Ui, b: R, shown: f32) {
        let (x, y) = place();
        let (wide, tall) = if x == 0 { (b.w, round(b.h * shown)) } else { (round(b.w * shown), b.h) };
        if wide < 1.0 || tall < 1.0 {
            return;
        }
        let rad = u.rad(RADIUS_XL).min(tall / 2.0).min(wide / 2.0);
        let card = r(if x > 0 { b.right() - wide } else { b.x }, if x == 0 && y > 0 { b.bottom() - tall } else { b.y }, wide, tall);
        u.c.fill(card, rad, u.p.surface, prefs::num(S::OsdAlpha));
        if prefs::on(S::OsdBorder) {
            u.c.border(card, rad, u.s(BORDER).max(1.0), u.p.outline_variant, 1.0);
        }
        u.c.clip = u.c.clip.both(&card);
        u.c.alpha = u.inside;
        let (pad, glyph, gap) = (u.s(MD), u.s(TITLE + 4.0), u.s(SM + XS / 2.0));
        let (ink, text) = if self.dim { (u.p.on_surface_variant, u.p.on_surface_variant) } else { (u.p.primary, u.p.on_surface) };
        let inner = b.w - 2.0 * pad;
        let Some(level) = self.level else {
            let w = u.wide(Face::Bold, BODY, &self.text).min(inner - glyph - gap);
            let x = round(b.cx() - (glyph + gap + w) / 2.0);
            u.icon(self.icon, TITLE + 4.0, x + glyph / 2.0, b.cy(), ink, 1.0);
            u.label(Face::Bold, BODY, &self.text, x + glyph + gap, b.cy(), w + 1.0, text, 1.0);
            return;
        };
        u.icon(self.icon, TITLE + 4.0, b.x + pad + glyph / 2.0, b.cy(), ink, 1.0);
        // The bar keeps its length whatever the number.
        let (most, w) = (u.wide(Face::Bold, BODY, "100%"), u.wide(Face::Bold, BODY, &self.text));
        u.label(Face::Bold, BODY, &self.text, b.right() - pad - w, b.cy(), w + 1.0, text, 1.0);
        let h = u.s(XS + 2.0);
        let q = r(b.x + pad + glyph + gap, round(b.cy() - h / 2.0), inner - glyph - 2.0 * gap - most.max(w), h);
        u.level(q, level, ink);
    }
}
