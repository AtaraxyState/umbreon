//! Finds "ff" in "Firefox": how well the letters of a query, in order, fit a name. Same rules and weights as fzy, which
//! Noctalia uses: letters that follow each other or begin a word count, gaps cost a little.
use alloc::string::String;
use alloc::vec::Vec;

/// Does not fit. Stays so whatever weight it is given.
pub const NO: f32 = f32::NEG_INFINITY;

pub fn lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// Accents do not matter: "parametres" finds "Paramètres".
pub(crate) fn plain(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        _ => c,
    }
}

/// `query` in lower case. `NO` when it does not fit; else higher is better, usually about one per letter.
pub fn score(query: &str, text: &str) -> f32 {
    let q: Vec<char> = query.chars().map(plain).collect();
    let raw: Vec<char> = text.chars().take(256).collect();
    let t: Vec<char> = raw.iter().map(|c| plain(c.to_lowercase().next().unwrap_or(*c))).collect();
    if q.is_empty() {
        return 0.0;
    }
    let mut rest = t.iter();
    if !q.iter().all(|c| rest.any(|d| c == d)) {
        return NO;
    }
    if q.len() == t.len() {
        return 1024.0;
    }
    let bonus: Vec<f32> = (0..t.len())
        .map(|i| match if i == 0 { '/' } else { raw[i - 1] } {
            _ if !raw[i].is_alphanumeric() => 0.0,
            '/' | '\\' => 0.9,
            '-' | '_' | ' ' => 0.8,
            '.' => 0.6,
            c if c.is_lowercase() && raw[i].is_uppercase() => 0.7,
            _ => 0.0,
        })
        .collect();
    // For each letter of the query: the best score when it lands exactly here, and here or before.
    let (mut here, mut best) = (alloc::vec![NO; t.len()], alloc::vec![NO; t.len()]);
    for (i, c) in q.iter().enumerate() {
        let gap = if i + 1 == q.len() { -0.005 } else { -0.01 };
        let (mut before_here, mut before_best, mut run) = (NO, NO, NO);
        for j in 0..t.len() {
            let s = if t[j] != *c {
                NO
            } else if i == 0 {
                j as f32 * -0.005 + bonus[j]
            } else {
                (before_best + bonus[j]).max(before_here + 1.0)
            };
            (before_here, before_best) = (here[j], best[j]);
            run = s.max(run + gap);
            (here[j], best[j]) = (s, run);
        }
    }
    best[t.len() - 1]
}

/// A number for a name, to recognize it later.
pub fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_as_expected() {
        let rank = |q: &str, all: &[&str]| {
            let mut v: Vec<(f32, String)> = all.iter().map(|s| (score(q, s), String::from(*s))).filter(|s| s.0 > NO).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            v.into_iter().map(|x| x.1).collect::<Vec<_>>()
        };
        assert_eq!(rank("ff", &["Firefox", "Notepad", "Office"]), ["Office", "Firefox"]);
        assert_eq!(rank("fire", &["Fichiers récents", "Firefox"]), ["Firefox", "Fichiers récents"]);
        assert_eq!(rank("vs", &["Visual Studio Code", "Services"])[0], "Visual Studio Code");
        assert_eq!(rank("parametres", &["Paramètres"]), ["Paramètres"]);
        assert_eq!(score("steam", "Steam"), 1024.0);
        assert_eq!(score("zz", "Steam"), NO);
    }
}
