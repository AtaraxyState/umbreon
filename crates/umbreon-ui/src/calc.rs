//! The launcher's calculator: + - * / % ^ !, brackets, the usual functions, and units ("10 cm to in").
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

struct Parser<'a> {
    s: &'a str,
}

fn exp(v: f64) -> f64 {
    // 2^n times a short series on what is left.
    let n = crate::num::floor((v / core::f64::consts::LN_2 + 0.5) as f32) as i32;
    if n > 1023 {
        return f64::INFINITY;
    }
    if n < -1022 {
        return 0.0;
    }
    let r = v - n as f64 * core::f64::consts::LN_2;
    let (mut sum, mut term) = (1.0, 1.0);
    for i in 1..20 {
        term *= r / i as f64;
        sum += term;
    }
    sum * f64::from_bits(((1023 + n) as u64) << 52)
}

fn ln(v: f64) -> f64 {
    if v <= 0.0 {
        return f64::NAN;
    }
    let e = (v.to_bits() >> 52) as i32 - 1023;
    let m = f64::from_bits(v.to_bits() & 0x000F_FFFF_FFFF_FFFF | 0x3FF0_0000_0000_0000);
    let t = (m - 1.0) / (m + 1.0);
    let (mut sum, mut p) = (0.0, t);
    for i in 0..40 {
        sum += p / (2 * i + 1) as f64;
        p *= t * t;
    }
    2.0 * sum + e as f64 * core::f64::consts::LN_2
}

fn sin(v: f64) -> f64 {
    let turn = 2.0 * core::f64::consts::PI;
    let mut r = left(v, turn);
    if r > turn / 2.0 {
        r -= turn;
    } else if r < -turn / 2.0 {
        r += turn;
    }
    let (mut sum, mut term) = (r, r);
    for i in 1..16 {
        term *= -r * r / ((2 * i) * (2 * i + 1)) as f64;
        sum += term;
    }
    sum
}

fn atan(v: f64) -> f64 {
    // Halve the angle until the series is quick.
    if v.abs() > 0.2 { 2.0 * atan(v / (1.0 + root(1.0 + v * v))) } else { (0..14).rev().fold(0.0, |a, i| 1.0 / (2 * i + 1) as f64 * if i % 2 == 0 { 1.0 } else { -1.0 } + a * v * v) * v }
}

fn root(v: f64) -> f64 {
    use core::arch::x86_64::*;
    unsafe { _mm_cvtsd_f64(_mm_sqrt_sd(_mm_setzero_pd(), _mm_set_sd(v))) }
}

fn whole(v: f64) -> bool {
    v.abs() < 9e15 && v == v as i64 as f64
}

fn down(v: f64) -> f64 {
    let t = v as i64 as f64;
    if v.abs() > 9e15 { v } else if t > v { t - 1.0 } else { t }
}

/// What is left of a division. The usual operator asks for a C library.
fn left(a: f64, b: f64) -> f64 {
    let q = a / b;
    a - b * if q < 0.0 { -down(-q) } else { down(q) }
}

fn pow(a: f64, b: f64) -> f64 {
    if whole(b) && b.abs() < 1100.0 {
        let p = (0..b.abs() as i32).fold(1.0, |p, _| p * a);
        return if b < 0.0 { 1.0 / p } else { p };
    }
    exp(b * ln(a))
}

impl Parser<'_> {
    fn eat(&mut self, c: char) -> bool {
        self.s = self.s.trim_start();
        let r = self.s.strip_prefix(c);
        self.s = r.unwrap_or(self.s);
        r.is_some()
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat('+') {
                v += self.product()?;
            } else if self.eat('-') || self.eat('−') {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.signed()?;
        loop {
            if self.eat('*') || self.eat('×') || self.eat('·') {
                v *= self.signed()?;
            } else if self.eat('/') || self.eat('÷') || self.eat(':') {
                v /= self.signed()?;
            } else if self.s.trim_start().starts_with(|c: char| c == '(' || c.is_alphabetic()) {
                v *= self.power()?;
            } else {
                return Some(v);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        if self.eat('-') || self.eat('−') { self.signed().map(|v| -v) } else if self.eat('+') { self.signed() } else { self.power() }
    }

    fn power(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat('!') {
                if v < 0.0 || v > 170.0 || !whole(v) {
                    return None;
                }
                v = (2..=v as i32).fold(1.0, |p, i| p * i as f64);
            } else if self.eat('²') {
                v *= v;
            } else if self.eat('%') {
                // "7 % 4" is what is left of a division, "20%" a fifth.
                v = if self.s.trim_start().starts_with(|c: char| c.is_ascii_digit() || c == '(') { left(v, self.power()?) } else { v / 100.0 };
            } else {
                break;
            }
        }
        let twice = self.s.trim_start().starts_with("**");
        if twice {
            self.s = &self.s.trim_start()[1..];
        }
        if twice && self.eat('*') || self.eat('^') { Some(pow(v, self.signed()?)) } else { Some(v) }
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.sum()?;
            self.eat(')');
            return Some(v);
        }
        self.s = self.s.trim_start();
        if self.s.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',') {
            return self.number();
        }
        let end = self.s.find(|c: char| !c.is_alphabetic() && c != '√').unwrap_or(self.s.len());
        let name = &self.s[..end];
        self.s = &self.s[end..];
        match name {
            "" => return None,
            "pi" | "π" => return Some(core::f64::consts::PI),
            "e" => return Some(core::f64::consts::E),
            "tau" => return Some(core::f64::consts::TAU),
            _ => {}
        }
        let v = self.atom()?;
        let deg = core::f64::consts::PI / 180.0;
        Some(match name {
            "sqrt" | "√" => root(v),
            "cbrt" => if v < 0.0 { -exp(ln(-v) / 3.0) } else if v == 0.0 { 0.0 } else { exp(ln(v) / 3.0) },
            "sin" => sin(v),
            "cos" => sin(v + core::f64::consts::FRAC_PI_2),
            "tan" => sin(v) / sin(v + core::f64::consts::FRAC_PI_2),
            "atan" => atan(v),
            "asin" => atan(v / root(1.0 - v * v)),
            "acos" => core::f64::consts::FRAC_PI_2 - atan(v / root(1.0 - v * v)),
            "rad" => v * deg,
            "deg" => v / deg,
            "ln" => ln(v),
            "log" => ln(v) / core::f64::consts::LN_10,
            "exp" => exp(v),
            "abs" => v.abs(),
            "floor" => down(v),
            "ceil" => -down(-v),
            "round" => down(v + 0.5),
            _ => return None,
        })
    }

    fn number(&mut self) -> Option<f64> {
        for (mark, base) in [("0x", 16), ("0b", 2)] {
            if let Some(r) = self.s.strip_prefix(mark) {
                let end = r.find(|c: char| !c.is_digit(base)).unwrap_or(r.len());
                self.s = &r[end..];
                return i64::from_str_radix(&r[..end], base).ok().map(|v| v as f64);
            }
        }
        let mut end = self.s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(self.s.len());
        let b = self.s.as_bytes();
        if end > 0 && matches!(b.get(end), Some(b'e' | b'E')) {
            let sign = matches!(b.get(end + 1), Some(b'+' | b'-')) as usize;
            let n = b[end + 1 + sign..].iter().take_while(|c| c.is_ascii_digit()).count();
            end += if n > 0 { 1 + sign + n } else { 0 };
        }
        let t: String = self.s[..end].chars().map(|c| if c == ',' { '.' } else { c }).collect();
        self.s = &self.s[end..];
        t.parse().ok()
    }
}

/// Name, kind (length, mass…), size in the kind's own unit.
const UNITS: &[(&str, u8, f64)] = &[
    ("mm", 0, 0.001), ("cm", 0, 0.01), ("dm", 0, 0.1), ("m", 0, 1.0), ("km", 0, 1000.0), ("in", 0, 0.0254), ("inch", 0, 0.0254), ("ft", 0, 0.3048), ("yd", 0, 0.9144), ("mi", 0, 1609.344), ("nmi", 0, 1852.0),
    ("mg", 1, 1e-6), ("g", 1, 0.001), ("kg", 1, 1.0), ("t", 1, 1000.0), ("oz", 1, 0.028_349_523_125), ("lb", 1, 0.453_592_37), ("lbs", 1, 0.453_592_37),
    ("ms", 2, 0.001), ("s", 2, 1.0), ("min", 2, 60.0), ("h", 2, 3600.0), ("d", 2, 86400.0), ("day", 2, 86400.0), ("days", 2, 86400.0), ("week", 2, 604800.0), ("weeks", 2, 604800.0), ("year", 2, 31_557_600.0),
    ("ml", 3, 0.001), ("cl", 3, 0.01), ("dl", 3, 0.1), ("l", 3, 1.0), ("m3", 3, 1000.0), ("gal", 3, 3.785_411_784), ("cup", 3, 0.236_588_236_5),
    ("b", 4, 1.0), ("kb", 4, 1e3), ("mb", 4, 1e6), ("gb", 4, 1e9), ("tb", 4, 1e12), ("kib", 4, 1024.0), ("mib", 4, 1_048_576.0), ("gib", 4, 1_073_741_824.0), ("tib", 4, 1_099_511_627_776.0),
    ("m/s", 5, 1.0), ("km/h", 5, 1.0 / 3.6), ("kmh", 5, 1.0 / 3.6), ("mph", 5, 0.44704), ("kn", 5, 0.514_444_444_444),
    ("j", 6, 1.0), ("kj", 6, 1000.0), ("cal", 6, 4.184), ("kcal", 6, 4184.0), ("wh", 6, 3600.0), ("kwh", 6, 3.6e6),
    ("w", 7, 1.0), ("kw", 7, 1000.0), ("hp", 7, 745.699_871_582), ("cv", 7, 735.498_75),
];

/// Money: its code in the upper 24 bits, and how many millionths of it a euro is worth. Nothing until someone knows.
static RATES: [AtomicU64; 48] = [const { AtomicU64::new(0) }; 48];
const MONEY: u8 = 20;

/// The rates of the day, as the European Central Bank writes them. False when there are none in it.
pub fn rates(xml: &str) -> bool {
    let one = |c: &str| {
        let mut quoted = c.split(['\'', '"']);
        let code = quoted.nth(1)?.as_bytes().try_into().ok()?;
        let rate = quoted.nth(1)?.parse::<f64>().ok().filter(|r| *r > 0.0 && *r < 1e6)?;
        Some(packed(code) << 40 | (rate * 1e6 + 0.5) as u64)
    };
    let mut all = xml.split("<Cube currency=").skip(1).filter_map(one).peekable();
    let any = all.peek().is_some();
    let mut all = any.then_some(packed(*b"EUR") << 40 | 1_000_000).into_iter().chain(all);
    RATES.iter().for_each(|r| r.store(all.next().unwrap_or(0), Relaxed));
    any
}

fn packed(c: [u8; 3]) -> u64 {
    (c[0] as u64) << 16 | (c[1] as u64) << 8 | c[2] as u64
}

fn rate(c: [u8; 3]) -> Option<f64> {
    RATES.iter().map(|r| r.load(Relaxed)).find(|r| r >> 40 == packed(c)).map(|r| (r & 0xFF_FFFF_FFFF) as f64 / 1e6)
}

/// The code of a currency, however it is written.
fn money(s: &str) -> Option<[u8; 3]> {
    let l = s.trim().to_ascii_lowercase();
    let code = match l.as_str() {
        "€" | "euro" | "euros" => *b"EUR",
        "$" | "dollar" | "dollars" => *b"USD",
        "£" | "pound" | "pounds" => *b"GBP",
        "¥" | "yen" | "yens" => *b"JPY",
        _ => l.to_ascii_uppercase().as_bytes().try_into().ok()?,
    };
    rate(code).map(|_| code)
}

fn unit(s: &str) -> Option<(u8, f64)> {
    if let Some(r) = money(s).and_then(rate) {
        return Some((MONEY, 1.0 / r));
    }
    let l = s.trim().to_ascii_lowercase();
    UNITS.iter().find(|u| u.0 == l).map(|u| (u.1, u.2))
}

/// "10 cm to in", "72 f in c". The value, and the unit it is in.
fn convert(s: &str) -> Option<(f64, &str)> {
    // "$10 to eur" is "10$ to eur".
    if let Some(c) = s.chars().next().filter(|c| "$€£¥".contains(*c)) {
        let (left, to) = s[c.len_utf8()..].split_once(' ')?;
        let v = Parser { s: left }.number()?;
        let to = [" to ", " en ", " in ", " -> ", " as "].iter().find_map(|w| s.rsplit_once(w)).map(|t| t.1).filter(|_| !to.is_empty())?;
        let (a, b) = (unit(&s[..c.len_utf8()])?, unit(to)?);
        return (a.0 == b.0).then_some((v * a.1 / b.1, to));
    }

    let (left, to) = [" to ", " en ", " in ", " -> ", " as "].iter().find_map(|w| s.rsplit_once(w))?;
    let left = left.trim();
    let at = left.char_indices().find(|(i, c)| c.is_alphabetic() || "°$€£¥".contains(*c) && *i > 0)?.0;
    let mut p = Parser { s: &left[..at] };
    let v = p.sum().filter(|_| p.s.trim().is_empty())?;
    let (from, to) = (left[at..].trim(), to.trim());
    let heat = |u: &str| match u.trim_start_matches('°').to_ascii_lowercase().as_str() {
        "c" => Some((1.0, 273.15)),
        "f" => Some((5.0 / 9.0, 459.67 * 5.0 / 9.0)),
        "k" => Some((1.0, 0.0)),
        _ => None,
    };
    if let (Some(a), Some(b)) = (heat(from), heat(to)) {
        return Some(((v * a.0 + a.1 - b.1) / b.0, to));
    }
    let (a, b) = (unit(from)?, unit(to)?);
    (a.0 == b.0).then_some((v * a.1 / b.1, to))
}

/// At most ten significant digits, no useless zeros.
fn show(v: f64) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    if whole(v) {
        return Some(alloc::format!("{}", v as i64));
    }
    let (mut size, mut a) = (0i32, v.abs());
    while a >= 10.0 {
        (a, size) = (a / 10.0, size + 1);
    }
    while a > 0.0 && a < 1.0 {
        (a, size) = (a * 10.0, size - 1);
    }
    if !(-7..15).contains(&size) {
        return Some(alloc::format!("{:e}", v));
    }
    let s = alloc::format!("{:.*}", (9 - size).max(0) as usize, v);
    Some(if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s })
}

/// The answer to `s`, or nothing when it is not a calculation.
pub fn answer(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('=').trim();
    // Brackets nest as deep as the text is long.
    if s.len() > 200 || !s.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if let Some((v, u)) = convert(s) {
        // Nobody pays a thousandth of a cent.
        if let Some(c) = money(u) {
            let digits = if v != 0.0 && v.abs() < 0.1 { 4 } else { 2 };
            return Some(alloc::format!("{v:.digits$} {}", String::from_utf8_lossy(&c)));
        }
        return show(v).map(|n| alloc::format!("{n} {u}"));
    }
    let mut p = Parser { s };
    let v = p.sum().filter(|_| p.s.trim().is_empty())?;
    // A lone number is no question.
    if s.parse::<f64>().is_ok() {
        return None;
    }
    show(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_changes() {
        assert_eq!(answer("10 usd to eur"), None);
        assert!(!rates("<html>closed</html>"));
        assert!(rates("<Cube time='2026-12-24'><Cube currency='USD' rate='1.25'/><Cube currency=\"JPY\" rate=\"160\"/></Cube>"));
        for (q, a) in [("10 usd to eur", "8.00 EUR"), ("$10 to eur", "8.00 EUR"), ("10€ en $", "12.50 USD"), ("2*5 euros in dollars", "12.50 USD"), ("1 jpy to eur", "0.0063 EUR"), ("10 cm to in", "3.937007874 in")] {
            assert_eq!(answer(q).as_deref(), Some(a), "{q}");
        }
        assert_eq!(answer("10 usd to cm"), None);
        assert_eq!(answer("10 xyz to eur"), None);
        rates("");
    }

    #[test]
    fn answers() {
        for (q, a) in [
            ("2*(3+4)", "14"), ("1/3", "0.3333333333"), ("2^10", "1024"), ("2**3", "8"), ("-3^2", "-9"), ("sqrt(2)", "1.414213562"), ("sin(pi/6)", "0.5"), ("200*15%", "30"), ("7%4", "3"),
            ("0,1+0,2", "0.3"), ("5!", "120"), ("ln(e^3)", "3"), ("log(1000)", "3"), ("2^0.5", "1.414213562"), ("0xff+1", "256"), ("3(4)", "12"), ("1e3*2", "2000"), ("atan(1)*4", "3.141592654"),
            ("10 cm to in", "3.937007874 in"), ("72 f to c", "22.22222222 c"), ("5 gib in mb", "5368.70912 mb"), ("90 km/h to m/s", "25 m/s"), ("12/4=", "3"),
        ] {
            assert_eq!(answer(q).as_deref(), Some(a), "{q}");
        }
        for q in ["firefox", "7zip", "42", "1/0", "2+", "vs 2022", "(", "10 cm to kg"] {
            assert_eq!(answer(q), None, "{q}");
        }
    }
}
