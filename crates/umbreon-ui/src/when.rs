//! Dates and times as a pattern says: `%H:%M`, or `{:%H:%M}` as Noctalia writes some of them.
use alloc::format;
use alloc::string::String;
use core::fmt::Write;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Moment {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    /// From Sunday, 0.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// `named`: what depends on the language, by its letter: A and a the day, B and b the month, x the date, X the time, p before or
/// after noon.
pub fn stamp(pattern: &str, t: &Moment, named: &mut dyn FnMut(char) -> String) -> String {
    let p = pattern.strip_prefix("{:").and_then(|p| p.strip_suffix('}')).unwrap_or(pattern);
    let mut out = String::new();
    let mut c = p.chars();
    while let Some(x) = c.next() {
        if x != '%' {
            out.push(x);
            continue;
        }
        // `%-H` and the like: without a zero in front.
        let (mut x, mut bare) = (c.next().unwrap_or('%'), false);
        if matches!(x, '-' | 'O' | 'E' | '_' | '0') {
            (bare, x) = (x == '-', c.next().unwrap_or('%'));
        }
        let twelve = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
        let two = |v: u32| if bare { format!("{v}") } else { format!("{v:02}") };
        let s = match x {
            'H' => two(t.hour),
            'I' => two(twelve),
            'M' => two(t.minute),
            'S' => two(t.second),
            'd' => two(t.day),
            'm' => two(t.month),
            'y' => two(t.year % 100),
            'Y' => format!("{}", t.year),
            'e' => format!("{:>2}", t.day),
            'k' => format!("{:>2}", t.hour),
            'l' => format!("{twelve:>2}"),
            'u' => format!("{}", if t.weekday == 0 { 7 } else { t.weekday }),
            'w' => format!("{}", t.weekday),
            'R' => format!("{:02}:{:02}", t.hour, t.minute),
            'T' => format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second),
            'F' => format!("{}-{:02}-{:02}", t.year, t.month, t.day),
            'D' => format!("{:02}/{:02}/{:02}", t.month, t.day, t.year % 100),
            'n' => "\n".into(),
            't' => "\t".into(),
            '%' => "%".into(),
            'h' => named('b'),
            'A' | 'a' | 'B' | 'b' | 'x' | 'X' | 'p' => named(x),
            _ => {
                let _ = write!(out, "%{x}");
                continue;
            }
        };
        out.push_str(&s);
    }
    out
}

/// It changes with every second, not only with every minute.
pub fn seconds(pattern: &str) -> bool {
    ["%S", "%T", "%X", "%-S"].iter().any(|s| pattern.contains(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        let t = Moment { year: 2026, month: 12, day: 7, weekday: 1, hour: 0, minute: 5, second: 9 };
        let mut n = |c: char| String::from(match c { 'A' => "lundi", 'x' => "07/12/2026", _ => "?" });
        let mut s = |p: &str| stamp(p, &t, &mut n);
        assert_eq!(s("{:%H:%M}"), "00:05");
        assert_eq!(s("%A, %x"), "lundi, 07/12/2026");
        assert_eq!(s("screenshot_%Y%m%d_%H%M%S"), "screenshot_20261207_000509");
        assert_eq!(s("%-I:%M %p · %e %%%q%"), "12:05 ? ·  7 %%q%");
        assert!(seconds("%H:%M:%S") && !seconds("{:%H:%M}"));
    }
}
