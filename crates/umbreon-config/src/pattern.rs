//! The small part of regular expressions that window rules use: `^ $ . * + ? [..] (..) |` and `\` escapes.
use alloc::boxed::Box;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Char(char),
    Any,
    Set(Vec<(char, char)>, bool),
    Group(Vec<Vec<Node>>),
    Repeat(Box<Node>, usize, usize),
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern(Vec<Vec<Node>>);

impl Pattern {
    pub fn new(s: &str) -> Option<Pattern> {
        let c: Vec<char> = s.chars().collect();
        let mut i = 0;
        let p = alternatives(&c, &mut i)?;
        (i == c.len()).then_some(Pattern(p))
    }

    /// True when any part of `s` matches, as in Umbriel.
    pub fn is_match(&self, s: &str) -> bool {
        let c: Vec<char> = s.chars().collect();
        (0..=c.len()).any(|i| self.0.iter().any(|a| run(a, &c, i, &mut |_| true)))
    }
}

fn alternatives(c: &[char], i: &mut usize) -> Option<Vec<Vec<Node>>> {
    let mut all = Vec::from([Vec::new()]);
    while let Some(&ch) = c.get(*i) {
        *i += 1;
        let last = all.last_mut()?;
        let node = match ch {
            '|' => {
                all.push(Vec::new());
                continue;
            }
            ')' => {
                *i -= 1;
                break;
            }
            '(' => {
                if c.get(*i) == Some(&'?') {
                    // Only "(?:" makes sense here.
                    *i += 2;
                }
                let g = alternatives(c, i)?;
                (c.get(*i) == Some(&')')).then(|| *i += 1)?;
                Node::Group(g)
            }
            '[' => set(c, i)?,
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '*' | '+' | '?' => {
                let n = last.pop()?;
                let (a, b) = if ch == '*' { (0, usize::MAX) } else if ch == '+' { (1, usize::MAX) } else { (0, 1) };
                Node::Repeat(Box::new(n), a, b)
            }
            '\\' => {
                *i += 1;
                Node::Char(*c.get(*i - 1)?)
            }
            _ => Node::Char(ch),
        };
        last.push(node);
    }
    Some(all)
}

fn set(c: &[char], i: &mut usize) -> Option<Node> {
    let not = c.get(*i) == Some(&'^');
    *i += not as usize;
    let (mut v, first) = (Vec::new(), *i);
    loop {
        let mut a = *c.get(*i)?;
        *i += 1;
        if a == ']' && *i - 1 > first {
            return Some(Node::Set(v, not));
        }
        if a == '\\' {
            a = *c.get(*i)?;
            *i += 1;
        }
        match (c.get(*i), c.get(*i + 1)) {
            (Some('-'), Some(&b)) if b != ']' => {
                v.push((a, b));
                *i += 2;
            }
            _ => v.push((a, a)),
        }
    }
}

fn run(p: &[Node], c: &[char], i: usize, then: &mut dyn FnMut(usize) -> bool) -> bool {
    let Some((n, rest)) = p.split_first() else { return then(i) };
    let one = |ok: bool, then: &mut dyn FnMut(usize) -> bool| ok && run(rest, c, i + 1, then);
    match n {
        Node::Char(x) => one(c.get(i) == Some(x), then),
        Node::Any => one(i < c.len(), then),
        Node::Set(v, not) => one(c.get(i).is_some_and(|x| v.iter().any(|(a, b)| x >= a && x <= b) != *not), then),
        Node::Start => i == 0 && run(rest, c, i, then),
        Node::End => i == c.len() && run(rest, c, i, then),
        Node::Group(g) => g.iter().any(|a| run(a, c, i, &mut |j| run(rest, c, j, then))),
        Node::Repeat(n, min, max) => repeat(n, *min, *max, rest, c, i, then),
    }
}

fn repeat(n: &Node, min: usize, max: usize, rest: &[Node], c: &[char], i: usize, then: &mut dyn FnMut(usize) -> bool) -> bool {
    let more = max > 0
        && run(core::slice::from_ref(n), c, i, &mut |j| {
            j > i && repeat(n, min.saturating_sub(1), if max == usize::MAX { max } else { max - 1 }, rest, c, j, then)
        });
    more || (min == 0 && run(rest, c, i, then))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_like_a_regex() {
        let t = |p: &str, s: &str| Pattern::new(p).unwrap().is_match(s);
        assert!(t("^(Picture-in-Picture|Picture in picture)$", "Picture in picture"));
        assert!(!t("^(Picture-in-Picture|Picture in picture)$", "My Picture in picture"));
        assert!(t("^notificationtoasts_.+_desktop", "notificationtoasts_12_desktop_x"));
        assert!(!t("^notificationtoasts_.+_desktop", "notificationtoasts__desktop"));
        assert!(t("^org[.]gnome[.]Nautilus$", "org.gnome.Nautilus") && !t("^org[.]gnome$", "orgxgnome"));
        assert!(t("^steam_app_.*$", "steam_app_") && t("[0-9]+", "ab12") && !t("^[^a-c]+$", "xbx") && t("^colou?r$", "color"));
        assert!(t("^(ab|c)*$", "abcab") && !t("^(ab|c)*$", "abca") && t("a\\.b", "a.b") && !t("a\\.b", "axb") && t("", "x"));
        assert!(Pattern::new("(a").is_none() && Pattern::new("a)").is_none() && Pattern::new("*").is_none() && Pattern::new("[a").is_none());
    }
}
