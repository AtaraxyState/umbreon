//! What a program told Windows to notify: a small XML text, read without judging it.
use crate::toast::Toast;
use alloc::string::String;
use alloc::vec::Vec;

/// A button, and what the program wants back once it is pressed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Press {
    pub text: String,
    /// "foreground", "background", "protocol", "system", or "own" for what Umbreon itself does.
    pub how: String,
    pub with: String,
    /// Shown instead of the text, in ours.
    pub icon: Option<char>,
    /// The field it sends.
    pub field: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Letter {
    pub title: String,
    pub body: String,
    /// Where it comes from, when the program is only the messenger: a website.
    pub from: String,
    /// Addresses of pictures: the small one, whether it is round, the large one.
    pub picture: String,
    pub round: bool,
    pub large: String,
    pub open: Press,
    pub presses: Vec<Press>,
    /// The field to type in: its name and what it says when empty.
    pub field: Option<(String, String)>,
    /// Choices already made in lists.
    pub chosen: Vec<(String, String)>,
    /// Stays longer; stays until closed; matters more than others.
    pub long: bool,
    pub stays: bool,
    pub urgent: bool,
    /// An alarm clock: Windows lets nothing silence it.
    pub alarm: bool,
    /// It asks to come without a sound.
    pub silent: bool,
    /// Instead of a picture, in ours.
    pub icon: Option<char>,
}

/// What comes next in the text.
enum Part<'a> {
    /// Its name, its attributes, and whether it is closed at once.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(String),
}

struct Parts<'a>(&'a str);

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;
    fn next(&mut self) -> Option<Part<'a>> {
        loop {
            let s = self.0;
            if s.is_empty() {
                return None;
            }
            let Some(rest) = s.strip_prefix('<') else {
                let (t, rest) = s.split_at(s.find('<').unwrap_or(s.len()));
                self.0 = rest;
                return Some(Part::Text(plain(t)));
            };
            if let Some(t) = rest.strip_prefix("![CDATA[") {
                let (t, rest) = t.split_once("]]>").unwrap_or((t, ""));
                self.0 = rest;
                return Some(Part::Text(t.into()));
            }
            if let Some(t) = rest.strip_prefix("!--") {
                self.0 = t.split_once("-->").map_or("", |p| p.1);
                continue;
            }
            // A ">" may be inside quotes.
            let (mut quote, mut end) = (None, rest.len());
            for (i, c) in rest.char_indices() {
                match quote {
                    None if c == '>' => {
                        end = i;
                        break;
                    }
                    None if c == '"' || c == '\'' => quote = Some(c),
                    Some(q) if q == c => quote = None,
                    _ => {}
                }
            }
            let t = &rest[..end];
            self.0 = rest.get(end + 1..).unwrap_or("");
            if t.starts_with(['?', '!']) {
                continue;
            }
            if let Some(n) = t.strip_prefix('/') {
                return Some(Part::Close(n.trim()));
            }
            let (t, shut) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
            let n = t.find(char::is_whitespace).unwrap_or(t.len());
            return Some(Part::Open(&t[..n], &t[n..], shut));
        }
    }
}

/// "&amp;" and the like, as what they stand for.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let c = rest.find(';').filter(|e| *e < 12).and_then(|e| {
            let c = match &rest[1..e] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                n => {
                    let n = n.strip_prefix('#')?;
                    let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    char::from_u32(n)?
                }
            };
            Some((c, e + 1))
        });
        let (c, n) = c.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[n..];
    }
    out.push_str(rest);
    out
}

/// The value of an attribute, or nothing.
fn told(attributes: &str, name: &str) -> String {
    let mut s = attributes.trim_start();
    while let Some((n, rest)) = s.split_once('=') {
        let rest = rest.trim_start();
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some((v, rest)) = rest[1..].split_once(q) else { break };
        if n.trim().eq_ignore_ascii_case(name) {
            return plain(v);
        }
        s = rest.trim_start();
    }
    String::new()
}

pub fn read(s: &str) -> Option<Letter> {
    let mut l = Letter::default();
    let (mut texts, mut text): (Vec<String>, Option<(String, bool)>) = (Vec::new(), None);
    let (mut known, mut bindings, mut list) = (false, 0, None::<(String, String)>);
    for p in Parts(s) {
        match p {
            Part::Open("toast", a, _) => {
                known = true;
                l.open = Press { how: told(a, "activationType"), with: told(a, "launch"), ..Press::default() };
                l.long = told(a, "duration") == "long";
                let what = told(a, "scenario");
                l.stays = matches!(what.as_str(), "reminder" | "alarm" | "incomingCall");
                l.urgent = what == "urgent" || what == "incomingCall";
                l.alarm = what == "alarm";
            }
            Part::Open("audio", a, _) => l.silent = told(a, "silent") == "true",
            Part::Open("binding", ..) => bindings += 1,
            // Others are for other kinds of devices.
            Part::Open("text", a, false) if bindings == 1 => text = Some((String::new(), told(a, "placement") == "attribution")),
            Part::Open("image", a, _) if bindings == 1 => {
                let (src, place) = (told(a, "src"), told(a, "placement"));
                if place == "appLogoOverride" {
                    (l.picture, l.round) = (src, told(a, "hint-crop") == "circle");
                } else if s.contains("ToastImageAndText") {
                    // How it was told before Windows 10.
                    l.picture = src;
                } else if l.large.is_empty() || place == "hero" {
                    l.large = src;
                }
            }
            Part::Open("progress", a, _) if bindings == 1 => {
                let v = [told(a, "title"), told(a, "status")];
                texts.extend(v.into_iter().filter(|t| !t.is_empty() && !t.starts_with('{')));
            }
            Part::Open("input", a, shut) => match told(a, "type").as_str() {
                "text" if l.field.is_none() => l.field = Some((told(a, "id"), told(a, "placeHolderContent"))),
                "selection" if !shut => list = Some((told(a, "id"), told(a, "defaultInput"))),
                _ => {}
            },
            // Without a default, the first one.
            Part::Open("selection", a, _) => {
                if let Some((_, d)) = list.as_mut().filter(|l| l.1.is_empty()) {
                    *d = told(a, "id");
                }
            }
            Part::Close("input") => l.chosen.extend(list.take()),
            Part::Open("action", a, _) if told(a, "placement") != "contextMenu" => {
                l.presses.push(Press { text: told(a, "content"), how: told(a, "activationType"), with: told(a, "arguments"), field: told(a, "hint-inputId"), icon: None });
            }
            Part::Text(t) => {
                if let Some((s, _)) = &mut text {
                    s.push_str(&t);
                }
            }
            Part::Close("text") => {
                if let Some((t, from)) = text.take() {
                    let t = t.trim();
                    if from {
                        l.from = t.into();
                    } else if !t.is_empty() {
                        texts.push(t.into());
                    }
                }
            }
            _ => {}
        }
    }
    let mut texts = texts.into_iter();
    l.title = texts.next().unwrap_or_default();
    for t in texts {
        if !l.body.is_empty() {
            l.body.push('\n');
        }
        l.body += &t;
    }
    known.then_some(l)
}

impl Letter {
    /// The button that sends what is typed.
    pub fn sends(&self) -> Option<usize> {
        let (name, _) = self.field.as_ref()?;
        self.presses.iter().position(|p| p.field == *name).or(if self.presses.is_empty() { None } else { Some(0) })
    }

    pub fn toast(&self, id: u32, app: &str) -> Toast {
        Toast {
            id,
            app: if self.from.is_empty() { app.into() } else { alloc::format!("{} • {app}", self.from) },
            title: self.title.clone(),
            body: self.body.clone(),
            answers: self.presses.iter().map(|p| if p.text.is_empty() { "Open".into() } else { p.text.clone() }).collect(),
            reply: self.sends().map(|n| (n, self.field.as_ref().map_or(String::new(), |f| f.1.clone()))),
            lasts: if self.stays { None } else { Some(if self.long { 25_000.0 } else { crate::toast::STAY }) },
            urgent: self.urgent,
            icons: self.presses.iter().filter_map(|p| p.icon).collect(),
            icon: self.icon,
            round: self.round,
            art: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message() {
        let l = read(
            r#"<toast launch="a=1&amp;b=2" duration="long"><audio silent="true"/><visual><binding template="ToastGeneric"><image src="C:\x y\p.png" placement="appLogoOverride" hint-crop="circle"/>
            <text><![CDATA[Al & Bo]]></text><text hint-wrap='true'>Un &lt;b&gt; &#233;t&#xE9;
suite</text><text/><text placement="attribution">exemple.fr</text></binding><binding template="x"><text>non</text></binding></visual>
            <actions><input id="r" type="text" placeHolderContent="Écrire > ici"/><input id="s" type="selection"><selection id="10" content="dix"/><selection id="20" content="vingt"/></input>
            <action content="Ouvrir" arguments="o"/><action content="Répondre" arguments="r&quot;" hint-inputId="r" activationType="background"/><action placement="contextMenu" content="Non"/></actions></toast>"#,
        )
        .unwrap();
        assert_eq!((l.title.as_str(), l.body.as_str(), l.from.as_str()), ("Al & Bo", "Un <b> été\nsuite", "exemple.fr"));
        assert_eq!((l.picture.as_str(), l.round, l.long, l.open.with.as_str()), ("C:\\x y\\p.png", true, true, "a=1&b=2"));
        assert!(l.silent);
        assert_eq!((l.presses.len(), l.sends(), l.presses[1].with.as_str()), (2, Some(1), "r\""));
        assert_eq!(l.field, Some(("r".into(), "Écrire > ici".into())));
        assert_eq!(l.chosen, [(String::from("s"), String::from("10"))]);
        let t = l.toast(7, "Discord");
        assert_eq!((t.app.as_str(), t.lasts, t.reply), ("exemple.fr • Discord", Some(25_000.0), Some((1, "Écrire > ici".into()))));
    }

    #[test]
    fn old_and_broken_ones() {
        let l = read(r#"<?xml version="1.0"?><toast><visual><binding template="ToastText02"><text id="1">Titre</text><text id="2">Corps</text></binding></visual></toast>"#).unwrap();
        assert_eq!((l.title.as_str(), l.body.as_str(), l.sends()), ("Titre", "Corps", None));
        for s in ["", "<", "<toast", "<toast a=", "<toast a='", "<text>&", "<toast><visual><binding><text>é&#99999999;</text>", "<toast><text>&;é"] {
            read(s);
        }
    }
}
