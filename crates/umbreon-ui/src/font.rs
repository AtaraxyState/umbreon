//! Text without Windows' help: reads the outlines from a TrueType font and fills them. The bundled fonts hold no hinting, so
//! outlines are only fitted vertically, x-height and capitals to whole pixels, which is what "slight" hinting does on Linux.
use crate::canvas::Picture;
use crate::num::*;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

pub struct Font {
    data: &'static [u8],
    loca: usize,
    glyf: usize,
    hmtx: usize,
    cmap: usize,
    kern: usize,
    pairs: usize,
    long: bool,
    metrics: usize,
    pub em: f32,
    pub ascent: f32,
    pub descent: f32,
    /// Heights of "x" and "H", in font units. Zero for icons, which are left as drawn.
    x_height: f32,
    cap: f32,
}

/// One glyph, filled: how much of each pixel it covers, and where it sits from the pen (y down).
pub struct Shape {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub cover: Vec<u8>,
    /// For icons: the exact size of the ink, which starts one pixel right of and below (0, 0).
    pub ink: (f32, f32),
}

impl Font {
    fn u16(&self, i: usize) -> u16 {
        u16::from_be_bytes([self.data[i], self.data[i + 1]])
    }
    fn i16(&self, i: usize) -> i16 {
        self.u16(i) as i16
    }
    fn u32(&self, i: usize) -> usize {
        (self.u16(i) as usize) << 16 | self.u16(i + 2) as usize
    }

    /// `data` may also be a collection (.ttc): its first font is taken.
    pub fn new(data: &'static [u8]) -> Font {
        let mut f = Font {
            data,
            loca: 0,
            glyf: 0,
            hmtx: 0,
            cmap: 0,
            kern: 0,
            pairs: 0,
            long: false,
            metrics: 1,
            em: 1000.0,
            ascent: 0.0,
            descent: 0.0,
            x_height: 0.0,
            cap: 0.0,
        };
        let head = if data.starts_with(b"ttcf") { f.u32(12) } else { 0 };
        for i in 0..f.u16(head + 4) as usize {
            let r = head + 12 + i * 16;
            let at = f.u32(r + 8);
            match &data[r..r + 4] {
                b"loca" => f.loca = at,
                b"glyf" => f.glyf = at,
                b"hmtx" => f.hmtx = at,
                b"head" => (f.em, f.long) = (f.u16(at + 18) as f32, f.u16(at + 50) != 0),
                b"hhea" => (f.ascent, f.descent, f.metrics) = (f.i16(at + 4) as f32, f.i16(at + 6) as f32, f.u16(at + 34) as usize),
                b"cmap" => {
                    // The last table read wins, so prefer the full one (format 12) when it is there.
                    for k in 0..f.u16(at + 2) as usize {
                        let t = at + f.u32(at + 4 + k * 8 + 4);
                        if f.cmap == 0 || f.u16(t) == 12 {
                            f.cmap = t;
                        }
                    }
                }
                b"kern" => (f.kern, f.pairs) = (at + 18, f.u16(at + 10) as usize),
                _ => {}
            }
        }
        // Fonts with other outlines than TrueType's are left empty.
        if f.glyf == 0 || f.cmap == 0 {
            return f;
        }
        if f.glyph('H') != 0 && f.glyph('x') != 0 {
            let top = |f: &Font, c| f.outline(f.glyph(c)).map_or(0.0, |g| f.i16(g + 8) as f32);
            (f.x_height, f.cap) = (top(&f, 'x'), top(&f, 'H'));
        }
        f
    }

    pub fn has(&self, c: char) -> bool {
        self.glyph(c) != 0
    }

    /// The shape of one glyph as it was drawn, without any fitting. For the layers of an emoji.
    fn plain(&self, g: usize, size: f32, by: (f32, f32)) -> Option<Shape> {
        let mut ink = Ink { lines: Vec::new(), points: Vec::new() };
        self.trace(self.outline(g)?, size / self.em, &Turn { m: [1.0, 0.0, 0.0, 1.0], x: by.0, y: by.1 }, &mut ink);
        ink.fill()
    }

    fn glyph(&self, c: char) -> usize {
        let (c, t) = (c as usize, self.cmap);
        if t == 0 {
            return 0;
        }
        if self.u16(t) == 12 {
            for g in 0..self.u32(t + 12) {
                let r = t + 16 + g * 12;
                if c >= self.u32(r) && c <= self.u32(r + 4) {
                    return self.u32(r + 8) + c - self.u32(r);
                }
            }
            return 0;
        }
        if c > 0xFFFF {
            return 0;
        }
        let n = self.u16(t + 6) as usize;
        let (ends, starts) = (t + 14, t + 16 + n);
        let (mut lo, mut hi) = (0, n / 2);
        while lo < hi {
            let m = (lo + hi) / 2;
            if (self.u16(ends + m * 2) as usize) < c { lo = m + 1 } else { hi = m }
        }
        let i = lo * 2;
        if i >= n || (self.u16(starts + i) as usize) > c {
            return 0;
        }
        let (delta, ranges) = (self.u16(starts + n + i) as usize, starts + 2 * n + i);
        let range = self.u16(ranges) as usize;
        if range == 0 {
            return c + delta & 0xFFFF;
        }
        let g = self.u16(ranges + range + (c - self.u16(starts + i) as usize) * 2) as usize;
        if g == 0 { 0 } else { g + delta & 0xFFFF }
    }

    fn outline(&self, g: usize) -> Option<usize> {
        let at = |i: usize| if self.long { self.u32(self.loca + i * 4) } else { self.u16(self.loca + i * 2) as usize * 2 };
        let (a, b) = (at(g), at(g + 1));
        (b > a).then_some(self.glyf + a)
    }

    fn advance(&self, g: usize) -> f32 {
        self.u16(self.hmtx + g.min(self.metrics - 1) * 4) as f32
    }

    fn kerning(&self, a: usize, b: usize) -> f32 {
        let (key, mut lo, mut hi) = (a << 16 | b, 0, self.pairs);
        while lo < hi {
            let m = (lo + hi) / 2;
            let k = self.u32(self.kern + m * 6);
            if k == key {
                return self.i16(self.kern + m * 6 + 4) as f32;
            }
            if k < key { lo = m + 1 } else { hi = m }
        }
        0.0
    }

    /// Height of capitals in pixels at this size, as drawn.
    pub fn cap_height(&self, size: f32) -> f32 {
        round(self.cap * size / self.em)
    }

    /// From font units (y up) to pixels (y up), with the x-height and the capitals on whole pixels.
    fn fit(&self, y: f32, s: f32) -> f32 {
        if self.cap == 0.0 || y <= 0.0 {
            return y * s;
        }
        let (x, c) = (round(self.x_height * s), round(self.cap * s));
        if y <= self.x_height {
            y / self.x_height * x
        } else if y <= self.cap {
            x + (y - self.x_height) / (self.cap - self.x_height) * (c - x)
        } else {
            c + (y - self.cap) * s
        }
    }

    fn fill(&self, g: usize, size: f32) -> Option<Shape> {
        let at = self.outline(g)?;
        let mut ink = Ink { lines: Vec::new(), points: Vec::new() };
        self.trace(at, size / self.em, &Turn { m: [1.0, 0.0, 0.0, 1.0], x: 0.0, y: 0.0 }, &mut ink);
        if self.cap > 0.0 {
            return ink.fill();
        }
        // Icons start on a whole pixel, give or take the quarter that cairo rounds to.
        let (mut x0, mut y0, mut x1, mut y1) = ink.bounds()?;
        for p in &ink.points {
            (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
        }
        let quarter = |v: f32| floor(4.0 * (1.0 - v) + 0.5) / 4.0;
        let (dx, dy) = (quarter(x0), quarter(y0));
        ink.lines.iter_mut().for_each(|l| *l = [l[0] + dx, l[1] + dy, l[2] + dx, l[3] + dy]);
        let mut g = ink.fill()?;
        g.ink = (x1 - x0, y1 - y0);
        Some(g)
    }

    fn trace(&self, at: usize, s: f32, to: &Turn, ink: &mut Ink) {
        let n = self.i16(at);
        let mut p = at + 10;
        if n < 0 {
            loop {
                let (flags, g) = (self.u16(p), self.u16(p + 2) as usize);
                p += 4;
                let (dx, dy) = if flags & 1 != 0 {
                    p += 4;
                    (self.i16(p - 4) as f32, self.i16(p - 2) as f32)
                } else {
                    p += 2;
                    (self.data[p - 2] as i8 as f32, self.data[p - 1] as i8 as f32)
                };
                // How the part is stretched or turned, in 1/16384.
                let mut two = || {
                    p += 2;
                    self.i16(p - 2) as f32 / 16384.0
                };
                let m = match flags & 0xC8 {
                    8 => {
                        let k = two();
                        [k, 0.0, 0.0, k]
                    }
                    0x40 => [two(), 0.0, 0.0, two()],
                    0x80 => [two(), two(), two(), two()],
                    _ => [1.0, 0.0, 0.0, 1.0],
                };
                if let Some(o) = self.outline(g) {
                    self.trace(o, s, &to.then(m, dx, dy), ink);
                }
                if flags & 0x20 == 0 {
                    return;
                }
            }
        }
        let n = n as usize;
        let ends = p;
        let count = self.u16(ends + n * 2 - 2) as usize + 1;
        p = ends + n * 2 + 2 + self.u16(ends + n * 2) as usize;
        let mut flags = Vec::with_capacity(count);
        while flags.len() < count {
            let f = self.data[p];
            p += 1;
            flags.push(f);
            if f & 8 != 0 {
                for _ in 0..self.data[p] {
                    flags.push(f);
                }
                p += 1;
            }
        }
        let mut read = |short: u8, same: u8| -> Vec<f32> {
            let mut v = 0i32;
            flags
                .iter()
                .map(|f| {
                    if f & short != 0 {
                        let d = self.data[p] as i32;
                        p += 1;
                        v += if f & same != 0 { d } else { -d };
                    } else if f & same == 0 {
                        v += self.i16(p) as i32;
                        p += 2;
                    }
                    v as f32
                })
                .collect()
        };
        let (xs, ys) = (read(2, 16), read(4, 32));
        // FreeType works in 64ths of a pixel.
        let grid = |v: f32| round(v * 64.0) / 64.0;
        let point = |i: usize| {
            let (x, y) = to.at(xs[i], ys[i]);
            (grid(x * s), grid(-self.fit(y, s)), flags[i] & 1 != 0)
        };
        let mut first = 0;
        for c in 0..n {
            let last = self.u16(ends + c * 2) as usize;
            let len = last + 1 - first;
            if len > 1 {
                let pt = |k: usize| point(first + k % len);
                let mid = |a: (f32, f32, bool), b: (f32, f32, bool)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                // Start on the outline: at the first point, or between two control points.
                let begin = if pt(0).2 { 0 } else { len - 1 };
                let start = if pt(begin).2 { (pt(begin).0, pt(begin).1) } else { mid(pt(begin), pt(begin + 1)) };
                let (mut pen, mut ctl) = (start, None::<(f32, f32, bool)>);
                for k in 1..=len {
                    let q = pt(begin + k);
                    match (ctl, q.2) {
                        (None, true) => {
                            ink.line(pen, (q.0, q.1));
                            pen = (q.0, q.1);
                        }
                        (None, false) => ctl = Some(q),
                        (Some(a), true) => {
                            ink.curve(pen, (a.0, a.1), (q.0, q.1));
                            (pen, ctl) = ((q.0, q.1), None);
                        }
                        (Some(a), false) => {
                            let m = mid(a, q);
                            ink.curve(pen, (a.0, a.1), m);
                            (pen, ctl) = (m, Some(q));
                        }
                    }
                }
                match ctl {
                    Some(a) => ink.curve(pen, (a.0, a.1), start),
                    None => ink.line(pen, start),
                }
            }
            first = last + 1;
        }
    }
}

/// Where the parts of a glyph go.
struct Turn {
    m: [f32; 4],
    x: f32,
    y: f32,
}

impl Turn {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.m[0] + y * self.m[2] + self.x, x * self.m[1] + y * self.m[3] + self.y)
    }
    /// First `m` and the shift, then this one.
    fn then(&self, m: [f32; 4], dx: f32, dy: f32) -> Turn {
        let n = &self.m;
        let (x, y) = self.at(dx, dy);
        let mul = |a: f32, b: f32| (a * n[0] + b * n[2], a * n[1] + b * n[3]);
        let ((a, b), (c, d)) = (mul(m[0], m[1]), mul(m[2], m[3]));
        Turn { m: [a, b, c, d], x, y }
    }
}

struct Ink {
    lines: Vec<[f32; 4]>,
    /// Those the curves bend towards, which FreeType counts in an icon's size.
    points: Vec<(f32, f32)>,
}

impl Ink {
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        if a.1 != b.1 || a.0 != b.0 {
            self.lines.push([a.0, a.1, b.0, b.1]);
        }
    }

    fn curve(&mut self, a: (f32, f32), c: (f32, f32), b: (f32, f32)) {
        self.points.push(c);
        // How far the control point is from the chord decides how many pieces are needed.
        let (dx, dy) = (a.0 - 2.0 * c.0 + b.0, a.1 - 2.0 * c.1 + b.1);
        let n = (sqrt(sqrt(dx * dx + dy * dy) * 2.0) as i32 + 1).clamp(1, 16);
        let mut from = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let to = (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1);
            self.line(from, to);
            from = to;
        }
    }

    fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let first = self.lines.first()?;
        Some(self.lines.iter().fold((first[0], first[1], first[0], first[1]), |b, l| {
            (b.0.min(l[0]).min(l[2]), b.1.min(l[1]).min(l[3]), b.2.max(l[0]).max(l[2]), b.3.max(l[1]).max(l[3]))
        }))
    }

    /// Exact area covered in each pixel: every line adds what lies to its right, a running sum does the rest.
    fn fill(&self) -> Option<Shape> {
        let (x0, y0, x1, y1) = self.bounds()?;
        let (ox, oy) = (floor(x0) as i32, floor(y0) as i32);
        let (w, h) = (ceil(x1) as i32 - ox, ceil(y1) as i32 - oy);
        if w <= 0 || h <= 0 {
            return None;
        }
        // One more column, for what a line on the right edge hands to its neighbour.
        let row = w as usize + 2;
        let mut a = alloc::vec![0f32; row * h as usize];
        for l in &self.lines {
            let (mut p, mut q, mut dir) = ((l[0] - ox as f32, l[1] - oy as f32), (l[2] - ox as f32, l[3] - oy as f32), 1.0);
            if p.1 == q.1 {
                continue;
            }
            if p.1 > q.1 {
                (p, q, dir) = (q, p, -1.0);
            }
            let slope = (q.0 - p.0) / (q.1 - p.1);
            for y in p.1 as i32..(ceil(q.1) as i32).min(h) {
                let (top, end) = (p.1.max(y as f32), q.1.min(y as f32 + 1.0));
                let d = (end - top) * dir;
                if d == 0.0 {
                    continue;
                }
                let (xa, xb) = (p.0 + (top - p.1) * slope, p.0 + (end - p.1) * slope);
                let (l, r) = if xa < xb { (xa, xb) } else { (xb, xa) };
                let (li, ri) = (floor(l.max(0.0)), ceil(r));
                let base = y as usize * row;
                let (i, n) = (li as usize, (ri - li) as i32);
                if n <= 1 {
                    let part = d * (li + 1.0 - (l + r) / 2.0);
                    a[base + i] += part;
                    a[base + i + 1] += d - part;
                } else {
                    let per = 1.0 / (r - l);
                    let first = li + 1.0 - l;
                    let a0 = 0.5 * per * first * first;
                    let over = r - ri + 1.0;
                    let am = 0.5 * per * over * over;
                    a[base + i] += d * a0;
                    if n == 2 {
                        a[base + i + 1] += d * (1.0 - a0 - am);
                    } else {
                        let a1 = per * (1.5 - (l - li));
                        a[base + i + 1] += d * (a1 - a0);
                        for k in 2..n as usize - 1 {
                            a[base + i + k] += d * per;
                        }
                        let a2 = a1 + (n - 3) as f32 * per;
                        a[base + i + n as usize - 1] += d * (1.0 - a2 - am);
                    }
                    a[base + i + n as usize] += d * am;
                }
            }
        }
        let mut cover = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            let mut sum = 0.0;
            for x in 0..w as usize {
                sum += a[y * row + x];
                cover.push((sum.abs().min(1.0) * 255.0 + 0.5) as u8);
            }
        }
        Some(Shape { x: ox, y: oy, w, h, cover, ink: (0.0, 0.0) })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Face {
    Regular,
    Medium,
    Bold,
    Icon,
    /// Every character as wide.
    Mono,
    /// Large digits, and nothing else.
    Digits,
    /// As wide too. Without accents.
    MonoBold,
}

/// Emoji, from a font whose drawings are made of plain shapes in several colours (COLR version 0).
pub struct Emoji {
    font: Font,
    colr: usize,
    cpal: usize,
}

impl Emoji {
    pub fn new(data: &'static [u8]) -> Option<Emoji> {
        let mut e = Emoji { font: Font::new(data), colr: 0, cpal: 0 };
        (e.font.cap, e.font.x_height) = (0.0, 0.0);
        for i in 0..e.font.u16(4) as usize {
            match &data[12 + i * 16..16 + i * 16] {
                b"COLR" => e.colr = e.font.u32(20 + i * 16),
                b"CPAL" => e.cpal = e.font.u32(20 + i * 16),
                _ => {}
            }
        }
        (e.colr != 0 && e.cpal != 0 && e.font.glyf != 0).then_some(e)
    }

    /// `size` pixels wide and high.
    pub fn draw(&self, c: char, size: i32) -> Option<Picture> {
        let (f, g) = (&self.font, self.font.glyph(c));
        let (base, layers) = (self.colr + f.u32(self.colr + 4), self.colr + f.u32(self.colr + 8));
        let (mut lo, mut hi) = (0, f.u16(self.colr + 2) as usize);
        while lo < hi {
            let m = (lo + hi) / 2;
            if (f.u16(base + m * 6) as usize) < g { lo = m + 1 } else { hi = m }
        }
        if g == 0 || lo == f.u16(self.colr + 2) as usize || f.u16(base + lo * 6) as usize != g {
            return None;
        }
        let (first, n) = (f.u16(base + lo * 6 + 2) as usize, f.u16(base + lo * 6 + 4) as usize);
        // What is drawn fills the square, in its middle.
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for l in 0..n {
            if let Some(o) = f.outline(f.u16(layers + (first + l) * 4) as usize) {
                let v = |k: usize| f.i16(o + k) as f32;
                b = (b.0.min(v(2)), b.1.min(v(4)), b.2.max(v(6)), b.3.max(v(8)));
            }
        }
        let side = (b.2 - b.0).max(b.3 - b.1).max(1.0) * 1.04;
        let px = size as f32 / side * f.em;
        let by = ((side - b.0 - b.2) / 2.0, -(side + b.1 + b.3) / 2.0);
        let mut p = Picture { w: size, h: size, px: alloc::vec![0; (size * size) as usize] };
        let colours = self.cpal + f.u32(self.cpal + 8);
        let mut c = crate::canvas::Canvas::new(&mut p.px, size, size);
        for l in 0..n {
            let at = layers + (first + l) * 4;
            let i = colours + f.u16(at + 2) as usize * 4;
            let bgra = if f.u16(at + 2) == 0xFFFF { &[0, 0, 0, 255] } else { &f.data[i..i + 4] };
            if let Some(s) = f.plain(f.u16(at) as usize, px, by) {
                let rgb = (bgra[2] as u32) << 16 | (bgra[1] as u32) << 8 | bgra[0] as u32;
                c.stamp(&s, s.x, s.y, rgb, bgra[3] as f32 / 255.0);
            }
        }
        Some(p)
    }
}

/// The fonts, and the glyphs drawn lately. `forget` empties it when nothing is on screen.
pub struct Fonts {
    font: [Font; 7],
    /// For the characters they lack: Cyrillic, Chinese... Whoever has them adds them.
    pub more: Vec<Font>,
    drawn: BTreeMap<(Face, u32, u32), Option<Shape>>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            font: [
                Font::new(include_bytes!("../assets/noto-regular.ttf")),
                Font::new(include_bytes!("../assets/noto-medium.ttf")),
                Font::new(include_bytes!("../assets/noto-bold.ttf")),
                Font::new(include_bytes!("../assets/icons.ttf")),
                Font::new(include_bytes!("../assets/noto-mono.ttf")),
                Font::new(include_bytes!("../assets/digits.ttf")),
                Font::new(include_bytes!("../assets/noto-mono-bold.ttf")),
            ],
            more: Vec::new(),
            drawn: BTreeMap::new(),
        }
    }

    /// The font that has this character, the usual one if none does.
    fn who(&self, f: Face, c: char) -> (&Font, usize) {
        let usual = &self.font[f as usize];
        match usual.glyph(c) {
            0 if f != Face::Icon => self.more.iter().map(|m| (m, m.glyph(c))).find(|m| m.1 != 0).unwrap_or((usual, 0)),
            g => (usual, g),
        }
    }

    pub fn face(&self, f: Face) -> &Font {
        &self.font[f as usize]
    }

    pub fn forget(&mut self) {
        self.drawn.clear();
    }

    pub fn shape(&mut self, f: Face, c: char, size: f32) -> Option<&Shape> {
        let key = (f, c as u32, (size * 16.0) as u32);
        if !self.drawn.contains_key(&key) {
            let (font, g) = self.who(f, c);
            let s = font.fill(g, size);
            self.drawn.insert(key, s);
        }
        self.drawn.get(&key)?.as_ref()
    }

    /// Calls `each` with every character and its pen position; returns the width. Advances are whole pixels, as Pango's.
    pub fn walk(&self, f: Face, s: &str, size: f32, mut each: impl FnMut(char, f32)) -> f32 {
        let (mut x, mut last) = (0.0, None::<(&Font, usize)>);
        for c in s.chars() {
            let (font, g) = self.who(f, c);
            if let Some((l, g0)) = last {
                let kern = if core::ptr::eq(l, font) { font.kerning(g0, g) } else { 0.0 };
                x += round((l.advance(g0) + kern) * size / l.em);
            }
            each(c, x);
            last = Some((font, g));
        }
        last.map_or(0.0, |(l, g)| x + round(l.advance(g) * size / l.em))
    }

    pub fn width(&self, f: Face, s: &str, size: f32) -> f32 {
        self.walk(f, s, size, |_, _| {})
    }

    /// As much of `s` as fits in `max`, with "…" when it is cut.
    /// Cuts a text into lines, at spaces and after dashes. If it needs more than `most`, the last one ends with "…".
    pub fn wrap(&self, f: Face, s: &str, size: f32, max: f32, most: usize) -> Vec<alloc::string::String> {
        let mut out: Vec<alloc::string::String> = Vec::new();
        for (n, para) in s.trim().split('\n').enumerate() {
            let mut rest = para.trim_end();
            if rest.is_empty() && n > 0 && out.len() < most {
                out.push(Default::default());
            }
            while !rest.is_empty() {
                if out.len() == most {
                    if let Some(l) = out.last_mut() {
                        l.push(' ');
                        l.push_str(rest);
                        *l = match self.fit(f, l, size, max) {
                            t if t.ends_with('…') => t,
                            mut t => {
                                t.push('…');
                                t
                            }
                        };
                    }
                    return out;
                }
                // Where the line may end, and where it must.
                let (mut good, mut end, mut i, mut before) = (0, rest.len(), 0, ' ');
                self.walk(f, rest, size, |c, x| {
                    if i < end {
                        if c == ' ' && x - self.space(f, size) <= max || i > 0 && before == '-' && c != ' ' && c != '-' {
                            good = i;
                        }
                        if x > max && c != ' ' {
                            end = i;
                        }
                        before = c;
                        i += c.len_utf8();
                    }
                });
                if end < rest.len() {
                    end = if good > 0 { good } else { end.max(rest.chars().next().map_or(1, char::len_utf8)) };
                }
                out.push(rest[..end].trim_end().into());
                rest = rest[end..].trim_start();
            }
        }
        out
    }

    fn space(&self, f: Face, size: f32) -> f32 {
        self.width(f, " ", size)
    }

    pub fn fit(&self, f: Face, s: &str, size: f32, max: f32) -> alloc::string::String {
        if self.width(f, s, size) <= max {
            return s.into();
        }
        let room = max - self.width(f, "…", size);
        let (mut end, mut i) = (0, 0);
        self.walk(f, s, size, |c, x| {
            if x <= room {
                end = i;
            }
            i += c.len_utf8();
        });
        let mut o: alloc::string::String = s[..end].trim_end().into();
        o.push('…');
        o
    }
}
