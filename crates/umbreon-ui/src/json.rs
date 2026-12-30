//! Just enough of JSON to read what others write: palettes, and answers of servers.
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, PartialEq, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Table(Vec<(String, Json)>),
}

/// Deeper than this, it is not something we asked for.
const DEEP: u32 = 64;

impl Json {
    pub fn read(s: &str) -> Option<Json> {
        let mut r = Reader { s: s.trim_start_matches('\u{feff}').as_bytes(), i: 0 };
        let v = r.value(0)?;
        r.space();
        (r.i == r.s.len()).then_some(v)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Table(t) => t.iter().find(|e| e.0 == key).map(|e| &e.1),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        if let Json::Text(s) = self { Some(s) } else { None }
    }

    pub fn number(&self) -> Option<f64> {
        if let Json::Number(n) = self { Some(*n) } else { None }
    }

    pub fn list(&self) -> &[Json] {
        if let Json::List(l) = self { l } else { &[] }
    }

    /// The text under `key`, or nothing.
    pub fn string(&self, key: &str) -> &str {
        self.get(key).and_then(Json::text).unwrap_or("")
    }
}

/// `s` between quotes, as JSON wants it.
pub fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str("\\u00");
                for d in [c as u32 >> 4, c as u32 & 15] {
                    out.push(char::from_digit(d, 16).unwrap());
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let yes = self.s.get(self.i) == Some(&c);
        self.i += yes as usize;
        yes
    }

    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.s[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }

    fn value(&mut self, deep: u32) -> Option<Json> {
        self.space();
        if deep > DEEP {
            return None;
        }
        match *self.s.get(self.i)? {
            b'n' => self.word("null", Json::Null),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'"' => self.string().map(Json::Text),
            b'[' => {
                self.i += 1;
                let mut l = Vec::new();
                if self.eat(b']') {
                    return Some(Json::List(l));
                }
                loop {
                    l.push(self.value(deep + 1)?);
                    if self.eat(b']') {
                        return Some(Json::List(l));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut t = Vec::new();
                if self.eat(b'}') {
                    return Some(Json::Table(t));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    t.push((key, self.value(deep + 1)?));
                    if self.eat(b'}') {
                        return Some(Json::Table(t));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => {
                let from = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                core::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            let from = self.i;
            while !matches!(self.s.get(self.i)?, b'"' | b'\\') {
                self.i += 1;
            }
            out.push_str(core::str::from_utf8(&self.s[from..self.i]).ok()?);
            self.i += 1;
            if self.s[self.i - 1] == b'"' {
                return Some(out);
            }
            let c = *self.s.get(self.i)?;
            self.i += 1;
            out.push(match c {
                b'n' => '\n',
                b't' => '\t',
                b'r' => '\r',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'u' => {
                    let mut n = self.hex()?;
                    // Two halves make one character.
                    if (0xD800..0xDC00).contains(&n) && self.s[self.i..].starts_with(b"\\u") {
                        self.i += 2;
                        let low = self.hex()?;
                        n = 0x10000 + ((n - 0xD800) << 10) + low.wrapping_sub(0xDC00).min(0x3FF);
                    }
                    char::from_u32(n).unwrap_or('\u{fffd}')
                }
                c => c as char,
            });
        }
    }

    fn hex(&mut self) -> Option<u32> {
        let d = core::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(d, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads() {
        let j = Json::read(" {\"a\": [1, -2.5e1, true, null], \"b\": \"x\\n\\u00e9\\ud83d\\ude00\\\"\", \"c\": {}} ").unwrap();
        assert_eq!(j.get("a").unwrap().list()[1], Json::Number(-25.0));
        assert_eq!(j.string("b"), "x\né😀\"");
        assert_eq!(j.get("c"), Some(&Json::Table(Vec::new())));
        for bad in ["", "{", "[1,]", "{\"a\" 1}", "\"abc", "\"\\u12", "tru", "1 2", "[\"\\", "{\"a\":1,}"] {
            assert_eq!(Json::read(bad), None, "{bad}");
        }
        assert_eq!(Json::read(&"[".repeat(5000)), None);
        let mut s = String::new();
        quote("a\"\\\n\u{1}é", &mut s);
        assert_eq!(Json::read(&s), Some(Json::Text("a\"\\\n\u{1}é".into())));
    }
}
