//! A line of text being typed.
use crate::prefs::{self, S};
use alloc::string::String;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Char(char),
    Left,
    Right,
    Home,
    End,
    Back,
    Delete,
    Up,
    Down,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Default, Clone, Debug)]
pub struct Field {
    pub text: String,
    /// Where typing goes, in bytes, and the other end of the selection.
    pub caret: usize,
    pub anchor: usize,
}

impl Field {
    pub fn set(&mut self, s: &str) {
        self.text = s.into();
        self.caret = s.len();
        self.anchor = s.len();
    }

    /// The same, as dots: for a password.
    pub fn dots(&self) -> Field {
        let n = |b: usize| self.text[..b].chars().count() * 3;
        Field { text: self.text.chars().map(|_| '•').collect(), caret: n(self.caret), anchor: n(self.anchor) }
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected(&self) -> &str {
        let (a, b) = self.selection();
        &self.text[a..b]
    }

    /// In place of the selection. Line ends become spaces.
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.selection();
        let clean: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        self.text.replace_range(a..b, &clean);
        self.caret = a + clean.len();
        self.anchor = self.caret;
    }

    fn step(&self, back: bool, word: bool) -> usize {
        let near = |i: usize| if back { self.text[..i].chars().next_back() } else { self.text[i..].chars().next() };
        let mut i = self.caret;
        let mut seen = false;
        while let Some(c) = near(i) {
            if word && seen && !c.is_alphanumeric() {
                break;
            }
            seen |= c.is_alphanumeric();
            i = if back { i - c.len_utf8() } else { i + c.len_utf8() };
            if !word {
                break;
            }
        }
        i
    }

    /// Some(true) when the text changed, Some(false) when only the caret did, None when the key means nothing here.
    pub fn key(&mut self, k: Key, m: Mods) -> Option<bool> {
        let (a, b) = self.selection();
        let to = match k {
            // AltGr is Ctrl+Alt.
            Key::Char(c) if m.ctrl == m.alt && !c.is_control() => {
                self.insert(c.encode_utf8(&mut [0; 4]));
                return Some(true);
            }
            Key::Char(c @ ('a' | 'e' | 'u' | 'k' | 'w')) if m.ctrl && prefs::on(S::Readline) => {
                let to = match c {
                    'a' | 'u' => 0,
                    'e' | 'k' => self.text.len(),
                    _ => self.step(true, true),
                };
                if matches!(c, 'a' | 'e') {
                    (self.caret, self.anchor) = (to, to);
                    return Some(false);
                }
                // The others cut from the caret to there.
                self.anchor = to;
                let had = to != self.caret;
                self.insert("");
                return Some(had);
            }
            Key::Char('a') if m.ctrl => {
                (self.anchor, self.caret) = (0, self.text.len());
                return Some(false);
            }
            Key::Back | Key::Delete => {
                if a == b {
                    self.anchor = self.step(k == Key::Back, m.ctrl);
                }
                let had = self.anchor != self.caret;
                self.insert("");
                return Some(had);
            }
            Key::Left if a != b && !m.shift => a,
            Key::Right if a != b && !m.shift => b,
            Key::Left => self.step(true, m.ctrl),
            Key::Right => self.step(false, m.ctrl),
            Key::Home => 0,
            Key::End => self.text.len(),
            _ => return None,
        };
        self.caret = to;
        if !m.shift {
            self.anchor = to;
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing() {
        let (no, ctrl, shift) = (Mods::default(), Mods { ctrl: true, ..Default::default() }, Mods { shift: true, ..Default::default() });
        let mut f = Field::default();
        "héllo wörld".chars().for_each(|c| assert_eq!(f.key(Key::Char(c), no), Some(true)));
        f.key(Key::Back, ctrl);
        assert_eq!(f.text, "héllo ");
        f.key(Key::Left, no);
        f.key(Key::Back, no);
        assert_eq!((f.text.as_str(), f.caret), ("héll ", 5));
        f.key(Key::Home, shift);
        assert_eq!(f.selected(), "héll");
        f.key(Key::Char('@'), Mods { ctrl: true, alt: true, shift: false });
        assert_eq!((f.text.as_str(), f.caret), ("@ ", 1));
        f.key(Key::Char('a'), ctrl);
        assert_eq!(f.key(Key::Delete, no), Some(true));
        assert_eq!(f.key(Key::Back, no), Some(false));
        assert_eq!(f.text, "");
        assert_eq!(f.key(Key::Enter, no), None);
        crate::prefs::with(&[(S::Readline, crate::prefs::Value::On(true))], || {
            f.insert("un deux trois");
            assert_eq!((f.key(Key::Char('w'), ctrl), f.text.as_str()), (Some(true), "un deux "));
            assert_eq!((f.key(Key::Char('a'), ctrl), f.caret, f.anchor), (Some(false), 0, 0));
            assert_eq!((f.key(Key::Char('k'), ctrl), f.text.as_str()), (Some(true), ""));
        });
    }
}
