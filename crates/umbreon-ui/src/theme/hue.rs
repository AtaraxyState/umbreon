//! Colours as the eye sees them: hue, chroma and tone, after Google's Material colour utilities (Apache-2.0).
use alloc::vec::Vec;
use core::f64::consts::PI;
use libm::{atan2, cos, fabs, floor, fmod, hypot, pow, round, sin, sqrt};

type V3 = [f64; 3];

/// White on a sunny day.
const WHITE: V3 = [95.047, 100.0, 108.883];
const TO_XYZ: [V3; 3] = [[0.41233895, 0.35762064, 0.18051042], [0.2126, 0.7152, 0.0722], [0.01932141, 0.11916382, 0.95034478]];
const FROM_XYZ: [V3; 3] = [[3.2406, -1.5372, -0.4986], [-0.9689, 1.8758, 0.0415], [0.0557, -0.2040, 1.0570]];

fn times(v: V3, m: &[V3; 3]) -> V3 {
    m.map(|r| v[0] * r[0] + v[1] * r[1] + v[2] * r[2])
}

/// 0 to 255, to 0 to 100.
fn linear(c: f64) -> f64 {
    let n = c / 255.0;
    if n <= 0.040449936 { n / 12.92 * 100.0 } else { pow((n + 0.055) / 1.055, 2.4) * 100.0 }
}

fn encoded(v: f64) -> f64 {
    let n = v / 100.0;
    (if n <= 0.0031308 { n * 12.92 } else { 1.055 * pow(n, 1.0 / 2.4) - 0.055 }) * 255.0
}

pub fn bytes(c: u32) -> [u32; 3] {
    [c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF]
}

pub fn joined(c: [u32; 3]) -> u32 {
    c[0] << 16 | c[1] << 8 | c[2]
}

fn from_linear(v: V3) -> u32 {
    joined(v.map(|v| round(encoded(v)).clamp(0.0, 255.0) as u32))
}

fn lights(c: u32) -> V3 {
    bytes(c).map(|c| linear(c as f64))
}

fn sign(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else if v == 0.0 { 0.0 } else { 1.0 }
}

/// An angle, 0 to 360.
pub fn turned(d: f64) -> f64 {
    if d < 0.0 { fmod(d, 360.0) + 360.0 } else if d >= 360.0 { fmod(d, 360.0) } else { d }
}

fn light_of(tone: f64) -> f64 {
    if tone > 8.0 {
        let c = (tone + 16.0) / 116.0;
        c * c * c * 100.0
    } else {
        tone / (24389.0 / 27.0) * 100.0
    }
}

fn tone_of(y: f64) -> f64 {
    let n = y / 100.0;
    if n <= 216.0 / 24389.0 { 24389.0 / 27.0 * n } else { 116.0 * pow(n, 1.0 / 3.0) - 16.0 }
}

// ---- how colours are close to each other ----

#[derive(Clone, Copy, Default)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

impl Lab {
    pub fn of(c: u32) -> Lab {
        let xyz = times(lights(c), &TO_XYZ);
        let f: V3 = core::array::from_fn(|i| {
            let n = xyz[i] / WHITE[i];
            if n > 216.0 / 24389.0 { pow(n, 1.0 / 3.0) } else { (24389.0 / 27.0 * n + 16.0) / 116.0 }
        });
        Lab { l: 116.0 * f[1] - 16.0, a: 500.0 * (f[0] - f[1]), b: 200.0 * (f[1] - f[2]) }
    }

    fn colour(self) -> u32 {
        let k = 24389.0 / 27.0;
        let fy = (self.l + 16.0) / 116.0;
        let side = |f: f64| if f * f * f > 216.0 / 24389.0 { f * f * f } else { (116.0 * f - 16.0) / k };
        let y = if self.l > 8.0 { fy * fy * fy } else { self.l / k };
        from_linear(times([side(self.a / 500.0 + fy) * WHITE[0], y * WHITE[1], side(fy - self.b / 200.0) * WHITE[2]], &FROM_XYZ))
    }

    fn far(self, o: Lab) -> f64 {
        let (l, a, b) = (self.l - o.l, self.a - o.a, self.b - o.b);
        l * l + a * a + b * b
    }
}

// ---- hue, chroma, tone ----

/// The room one looks at the screen in: an ordinary one.
const BACKGROUND: f64 = 0.184186503;
const AW: f64 = 29.981000900;
const NBB: f64 = 1.016919255;
const C: f64 = 0.689999998;
const FL: f64 = 0.388481468;
const Z: f64 = 1.909169555;
const DISCOUNT: V3 = [1.021177769, 0.986307740, 0.933960497];

#[derive(Clone, Copy)]
pub struct Hct {
    pub hue: f64,
    pub chroma: f64,
    pub tone: f64,
    pub colour: u32,
}

/// Red against green, and yellow against blue.
fn against(r: f64, g: f64, b: f64) -> (f64, f64) {
    ((11.0 * r + -12.0 * g + b) / 11.0, (r + g - 2.0 * b) / 9.0)
}

fn swing(hue: f64) -> f64 {
    0.25 * (cos(hue + 2.0) + 3.8)
}

impl Hct {
    pub fn of(colour: u32) -> Hct {
        let light = lights(colour);
        let xyz = times(light, &TO_XYZ);
        let cone = times(xyz, &[[0.401288, 0.650173, -0.051461], [-0.250268, 1.204414, 0.045854], [-0.002079, 0.048952, 0.953127]]);
        let [r, g, b]: V3 = core::array::from_fn(|i| {
            let d = DISCOUNT[i] * cone[i];
            let f = pow(FL * fabs(d) / 100.0, 0.42);
            sign(d) * 400.0 * f / (f + 27.13)
        });
        let (x, y) = against(r, g, b);
        let u = (20.0 * r + 20.0 * g + 21.0 * b) / 20.0;
        let p2 = (40.0 * r + 20.0 * g + b) / 20.0;
        let hue = turned(atan2(y, x) * 180.0 / PI);
        let j = 100.0 * pow(p2 * NBB / AW, C * Z);
        let near = if hue < 20.14 { hue + 360.0 } else { hue };
        let p1 = 50000.0 / 13.0 * swing(near * PI / 180.0) * NBB;
        let t = p1 * sqrt(x * x + y * y) / (u + 0.305);
        let alpha = pow(t, 0.9) * pow(1.64 - pow(0.29, BACKGROUND), 0.73);
        Hct { hue, chroma: alpha * sqrt(j / 100.0), tone: tone_of(TO_XYZ[1][0] * light[0] + TO_XYZ[1][1] * light[1] + TO_XYZ[1][2] * light[2]), colour }
    }

    /// The closest there is on a screen: the tone is kept, the chroma is what can be had.
    pub fn new(hue: f64, chroma: f64, tone: f64) -> Hct {
        Hct::of(solve(hue, chroma, tone))
    }
}

const FROM_DISCOUNT: [V3; 3] = [
    [1373.2198709594231, -1100.4251190754821, -7.278681089101213],
    [-271.815969077903, 559.6580465940733, -32.46047482791194],
    [1.9622899599665666, -57.173814538844006, 308.7233197812385],
];
const TO_DISCOUNT: [V3; 3] = [
    [0.001200833568784504, 0.002389694492170889, 0.0002795742885861124],
    [0.0005891086651375999, 0.0029785502573438758, 0.0003270666104008398],
    [0.00010146692491640572, 0.0005364214359186694, 0.0032979401770712076],
];

pub fn solve(hue: f64, chroma: f64, tone: f64) -> u32 {
    if chroma < 0.0001 || !(0.0001..=99.9999).contains(&tone) {
        return from_linear([light_of(tone); 3]);
    }
    let hue = turned(hue) / 180.0 * PI;
    let y = light_of(tone);
    direct(hue, chroma, y).unwrap_or_else(|| from_linear(edge(y, hue)))
}

/// By Newton's method. None: no screen shows that much chroma there.
fn direct(hue: f64, chroma: f64, y: f64) -> Option<u32> {
    let mut j = sqrt(y) * 11.0;
    let inner = 1.0 / pow(1.64 - pow(0.29, BACKGROUND), 0.73);
    let p1 = swing(hue) * (50000.0 / 13.0) * NBB;
    let (s, c) = (sin(hue), cos(hue));
    for round in 0..5 {
        let n = j / 100.0;
        let alpha = if chroma == 0.0 || j == 0.0 { 0.0 } else { chroma / sqrt(n) };
        let t = pow(alpha * inner, 1.0 / 0.9);
        let p2 = AW * pow(n, 1.0 / C / Z) / NBB;
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * c + 108.0 * t * s);
        let (a, b) = (gamma * c, gamma * s);
        let scaled = [460.0 * p2 + 451.0 * a + 288.0 * b, 460.0 * p2 - 891.0 * a - 261.0 * b, 460.0 * p2 - 220.0 * a - 6300.0 * b].map(|v| {
            let v = v / 1403.0;
            let base = 27.13 * fabs(v) / (400.0 - fabs(v));
            sign(v) * pow(if base > 0.0 { base } else { 0.0 }, 1.0 / 0.42)
        });
        let rgb = times(scaled, &FROM_DISCOUNT);
        if rgb.iter().any(|v| *v < 0.0) {
            return None;
        }
        let f = TO_XYZ[1][0] * rgb[0] + TO_XYZ[1][1] * rgb[1] + TO_XYZ[1][2] * rgb[2];
        if f <= 0.0 {
            return None;
        }
        if round == 4 || fabs(f - y) < 0.002 {
            return if rgb.iter().any(|v| *v > 100.01) { None } else { Some(from_linear(rgb)) };
        }
        j -= (f - y) * j / (2.0 * f);
    }
    None
}

fn hue_of(rgb: V3) -> f64 {
    let [r, g, b] = times(rgb, &TO_DISCOUNT).map(|v| {
        let f = pow(fabs(v), 0.42);
        sign(v) * 400.0 * f / (f + 27.13)
    });
    let (x, y) = against(r, g, b);
    atan2(y, x)
}

fn in_order(a: f64, b: f64, c: f64) -> bool {
    let clean = |v: f64| fmod(v + PI * 8.0, PI * 2.0);
    clean(b - a) < clean(c - a)
}

/// A corner of what the cube of colours shows at this light.
fn corner(y: f64, n: usize) -> Option<V3> {
    let (u, v) = (if n % 4 <= 1 { 0.0 } else { 100.0 }, if n % 2 == 0 { 0.0 } else { 100.0 });
    let [kr, kg, kb] = TO_XYZ[1];
    let ok = |v: f64| (0.0..=100.0).contains(&v);
    if n < 4 {
        let r = (y - u * kg - v * kb) / kr;
        ok(r).then_some([r, u, v])
    } else if n < 8 {
        let g = (y - v * kr - u * kb) / kg;
        ok(g).then_some([v, g, u])
    } else {
        let b = (y - u * kr - v * kg) / kb;
        ok(b).then_some([u, v, b])
    }
}

/// The colour of this hue and light at the edge of what a screen shows.
fn edge(y: f64, hue: f64) -> V3 {
    let mut ends: Option<[(V3, f64); 2]> = None;
    let mut uncut = true;
    for mid in (0..12).filter_map(|n| corner(y, n)) {
        let mid = (mid, hue_of(mid));
        let Some([left, right]) = &mut ends else {
            ends = Some([mid, mid]);
            continue;
        };
        if uncut || in_order(left.1, mid.1, right.1) {
            uncut = false;
            *(if in_order(left.1, hue, mid.1) { right } else { left }) = mid;
        }
    }
    let Some([(mut left, mut left_hue), (mut right, _)]) = ends else { return [y; 3] };
    for axis in 0..3 {
        if left[axis] == right[axis] {
            continue;
        }
        // Between two neighbouring values of a byte.
        let below = |v: f64| floor(encoded(v) - 0.5) as i32;
        let above = |v: f64| libm::ceil(encoded(v) - 0.5) as i32;
        let (mut l, mut r) = if left[axis] < right[axis] { (below(left[axis]), above(right[axis])) } else { (above(left[axis]), below(right[axis])) };
        for _ in 0..8 {
            if (r - l).abs() <= 1 {
                break;
            }
            let m = (l + r).div_euclid(2);
            let t = (linear(m as f64 + 0.5) - left[axis]) / (right[axis] - left[axis]);
            let mid: V3 = core::array::from_fn(|i| left[i] + (right[i] - left[i]) * t);
            let mid_hue = hue_of(mid);
            if in_order(left_hue, hue, mid_hue) {
                (right, r) = (mid, m);
            } else {
                (left, left_hue, l) = (mid, mid_hue, m);
            }
        }
    }
    core::array::from_fn(|i| (left[i] + right[i]) / 2.0)
}

// ---- the colour a picture is remembered by ----

const SIDE: usize = 33;
const MOST: usize = 128;

#[derive(Clone, Copy, Default)]
struct Cube {
    from: [usize; 3],
    to: [usize; 3],
    vol: usize,
}

/// Sums over every cube that begins at black, so that those over any other are quickly had: how many, red, green, blue,
/// and the squares.
struct Sums([Vec<i64>; 5]);

fn at(r: usize, g: usize, b: usize) -> usize {
    (r * SIDE + g) * SIDE + b
}

impl Sums {
    fn new(px: &[u32]) -> Sums {
        let mut s: [Vec<i64>; 5] = core::array::from_fn(|_| alloc::vec![0; SIDE * SIDE * SIDE]);
        for p in px {
            let c = bytes(*p).map(|v| v as i64);
            let [r, g, b] = c.map(|v| (v as usize >> 3) + 1);
            for (s, v) in s.iter_mut().zip([1, c[0], c[1], c[2], c[0] * c[0] + c[1] * c[1] + c[2] * c[2]]) {
                s[at(r, g, b)] += v;
            }
        }
        for s in &mut s {
            for r in 1..SIDE {
                let mut area = [0; SIDE];
                for g in 1..SIDE {
                    let mut line = 0;
                    for b in 1..SIDE {
                        line += s[at(r, g, b)];
                        area[b] += line;
                        s[at(r, g, b)] = s[at(r - 1, g, b)] + area[b];
                    }
                }
            }
        }
        Sums(s)
    }

    /// The side of a cube that faces `axis`, there.
    fn side(&self, c: &Cube, axis: usize, there: usize, what: usize) -> i64 {
        let (u, v) = ([1, 0, 0][axis], [2, 2, 1][axis]);
        let s = |x: usize, y: usize| {
            let mut p = [0; 3];
            (p[axis], p[u], p[v]) = (there, x, y);
            self.0[what][at(p[0], p[1], p[2])]
        };
        s(c.to[u], c.to[v]) - s(c.to[u], c.from[v]) - s(c.from[u], c.to[v]) + s(c.from[u], c.from[v])
    }

    fn inside(&self, c: &Cube, what: usize) -> i64 {
        self.side(c, 0, c.to[0], what) - self.side(c, 0, c.from[0], what)
    }

    /// How unlike each other the colours in it are.
    fn spread(&self, c: &Cube) -> f64 {
        if c.vol <= 1 {
            return 0.0;
        }
        let [n, r, g, b, sq] = core::array::from_fn(|i| self.inside(c, i) as f64);
        sq - (r * r + g * g + b * b) / n
    }

    /// Where to cut it across this axis, and how good that is.
    fn best(&self, c: &Cube, axis: usize) -> (f64, usize) {
        let whole: [i64; 4] = core::array::from_fn(|i| self.inside(c, i));
        let base: [i64; 4] = core::array::from_fn(|i| self.side(c, axis, c.from[axis], i));
        let good = |v: [i64; 4]| (v[1] as f64 * v[1] as f64 + v[2] as f64 * v[2] as f64 + v[3] as f64 * v[3] as f64) / v[0] as f64;
        let mut best = (0.0, 0);
        for i in c.from[axis] + 1..c.to[axis] {
            let half: [i64; 4] = core::array::from_fn(|n| self.side(c, axis, i, n) - base[n]);
            let rest: [i64; 4] = core::array::from_fn(|n| whole[n] - half[n]);
            if half[0] == 0 || rest[0] == 0 {
                continue;
            }
            let v = good(half) + good(rest);
            if v > best.0 {
                best = (v, i);
            }
        }
        best
    }

    fn cut(&self, c: &mut Cube) -> Option<Cube> {
        let v: [(f64, usize); 3] = core::array::from_fn(|a| self.best(c, a));
        let axis = if v[0].0 >= v[1].0 && v[0].0 >= v[2].0 { 0 } else if v[1].0 >= v[0].0 && v[1].0 >= v[2].0 { 1 } else { 2 };
        if v[axis].1 == 0 {
            return None;
        }
        let mut other = *c;
        c.to[axis] = v[axis].1;
        other.from[axis] = v[axis].1;
        for c in [c, &mut other] {
            c.vol = (0..3).map(|a| c.to[a] - c.from[a]).product();
        }
        Some(other)
    }
}

/// Wu's quantizer: a few colours that stand for all of them.
fn few(px: &[u32]) -> Vec<u32> {
    let sums = Sums::new(px);
    let mut cubes = alloc::vec![(Cube { from: [0; 3], to: [SIDE - 1; 3], vol: 0 }, 0.0)];
    let mut next = 0;
    while cubes.len() < MOST {
        if let Some(other) = sums.cut(&mut cubes[next].0) {
            cubes[next].1 = sums.spread(&cubes[next].0);
            cubes.push((other, sums.spread(&other)));
        } else {
            cubes[next].1 = 0.0;
        }
        next = 0;
        for (i, c) in cubes.iter().enumerate() {
            if c.1 > cubes[next].1 {
                next = i;
            }
        }
        if cubes[next].1 <= 0.0 {
            break;
        }
    }
    cubes.iter().map(|c| [0, 1, 2, 3].map(|i| sums.inside(&c.0, i))).filter(|s| s[0] > 0).map(|s| joined([s[1] / s[0], s[2] / s[0], s[3] / s[0]].map(|v| v as u32))).collect()
}

/// The same, drawn closer to what is there: each with how much of the picture it stands for.
fn groups(px: &[u32]) -> Vec<(u32, u32)> {
    // Each colour once, in the order they come.
    let mut order: Vec<(u32, u32)> = px.iter().enumerate().map(|(i, c)| (*c, i as u32)).collect();
    order.sort_unstable();
    let mut each: Vec<(u32, u32, u32)> = Vec::new();
    for (c, i) in order {
        match each.last_mut() {
            Some(e) if e.1 == c => e.2 += 1,
            _ => each.push((i, c, 1)),
        }
    }
    each.sort_unstable();
    let points: Vec<(Lab, f64)> = each.iter().map(|e| (Lab::of(e.1), e.2 as f64)).collect();
    let mut centres: Vec<Lab> = few(px).into_iter().map(Lab::of).collect();
    let n = centres.len().min(points.len());
    centres.truncate(n);
    if n == 0 {
        return Vec::new();
    }
    let mut mine: Vec<usize> = (0..points.len()).map(|i| i % n).collect();
    let mut count = alloc::vec![0.0; n];
    // Between two of them. Sorted in place, as matugen does: what is on the diagonal comes from the round before, and
    // the order is not that of the centres any more. The same colours as there are worth more than a better way.
    let mut apart = alloc::vec![0.0; n * n];
    for round in 0..10 {
        for i in 0..n {
            for j in i + 1..n {
                let d = centres[i].far(centres[j]);
                apart[j * n + i] = d;
                apart[i * n + j] = d;
            }
        }
        apart.chunks_exact_mut(n).for_each(|r| r.sort_unstable_by(f64::total_cmp));
        let mut moved = false;
        for (p, mine) in points.iter().zip(&mut mine) {
            let was = p.0.far(centres[*mine]);
            let (mut least, mut to) = (was, *mine);
            // Sorted: the ones too far away are the last ones.
            let near = apart[*mine * n..][..n].partition_point(|d| *d < 4.0 * was);
            for (j, c) in centres[..near].iter().enumerate() {
                let d = p.0.far(*c);
                if d < least {
                    (least, to) = (d, j);
                }
            }
            moved |= to != *mine;
            *mine = to;
        }
        if !moved && round > 0 {
            break;
        }
        let mut sums = alloc::vec![Lab::default(); n];
        count.fill(0.0);
        for ((p, k), m) in points.iter().zip(&mine) {
            let s = &mut sums[*m];
            count[*m] += k;
            (s.l, s.a, s.b) = (s.l + p.l * k, s.a + p.a * k, s.b + p.b * k);
        }
        for ((c, s), k) in centres.iter_mut().zip(&sums).zip(&count) {
            *c = if *k == 0.0 { Lab::default() } else { Lab { l: s.l / k, a: s.a / k, b: s.b / k } };
        }
    }
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (c, k) in centres.iter().zip(&count).filter(|c| *c.1 > 0.0) {
        let c = c.colour();
        if out.iter().all(|o| o.0 != c) {
            out.push((c, *k as u32));
        }
    }
    out
}

/// The most colourful of the colours there is much of.
fn seed(px: &[u32]) -> u32 {
    let all: Vec<(Hct, f64)> = groups(px).into_iter().map(|(c, k)| (Hct::of(c), k as f64)).filter(|c| c.0.chroma >= 5.0).collect();
    let total: f64 = all.iter().map(|c| c.1).sum();
    let mut share = [0.0; 360];
    all.iter().for_each(|(h, k)| share[floor(h.hue) as usize % 360] += k);
    // What is close counts together.
    let mut around = [0.0; 360];
    for (hue, k) in share.iter().enumerate() {
        for i in hue + 360 - 14..hue + 360 + 16 {
            around[i % 360] += k / total;
        }
    }
    let mut best: Option<(f64, u32)> = None;
    for (h, _) in &all {
        let k = around[round(h.hue) as usize % 360];
        if k <= 0.01 {
            continue;
        }
        let v = k * 100.0 * 0.7 + (h.chroma - 48.0) * if h.chroma < 48.0 { 0.1 } else { 0.3 };
        if best.is_none_or(|b| v > b.0) {
            best = Some((v, h.colour));
        }
    }
    best.map_or(0x4285F4, |b| b.1)
}

// ---- which tone each role has ----

fn ratio(a: f64, b: f64) -> f64 {
    let (a, b) = (light_of(a.clamp(0.0, 100.0)), light_of(b.clamp(0.0, 100.0)));
    (a.max(b) + 5.0) / (a.min(b) + 5.0)
}

/// The tone that is read on this one, with that much contrast if there is any.
fn over(under: f64, wanted: f64) -> f64 {
    let y = light_of(under);
    let fair = |light: f64, dark: f64, tone: f64| {
        let r = (light.max(dark) + 5.0) / (light.min(dark) + 5.0);
        (!(r < wanted && fabs(r - wanted) > 0.04) && (0.0..=100.0).contains(&tone)).then_some(tone)
    };
    // A little more than needed: screens do not show every tone.
    let up = wanted * (y + 5.0) - 5.0;
    let light = fair(up, y, tone_of(up) + 0.4).unwrap_or(100.0);
    let down = (y + 5.0) / wanted - 5.0;
    let dark = fair(y, down, tone_of(down) - 0.4).unwrap_or(0.0);
    let (l, d) = (ratio(light, under), ratio(dark, under));
    if round(under) < 60.0 {
        let same = fabs(l - d) < 0.1 && l < wanted && d < wanted;
        if l >= wanted || l >= d || same { light } else { dark }
    } else if d >= wanted || d >= l {
        dark
    } else {
        light
    }
}

fn read(under: f64, tone: f64, wanted: f64) -> f64 {
    if ratio(under, tone) >= wanted { tone } else { over(under, wanted) }
}

/// An accent and its container keep ten tones apart, the container closer to the surface.
fn pair(container: f64, accent: f64, dark: bool) -> (f64, f64) {
    let up = if dark { 1.0 } else { -1.0 };
    let (mut n, mut f) = (container, read(if dark { 24.0 } else { 87.0 }, accent, 4.5));
    if (f - n) * up < 10.0 {
        f = (n + 10.0 * up).clamp(0.0, 100.0);
        if (f - n) * up < 10.0 {
            n = (f - 10.0 * up).clamp(0.0, 100.0);
        }
    }
    // Nothing is read well between 50 and 60.
    let edge = if dark { 60.0 } else { 49.0 };
    if (50.0..60.0).contains(&n) {
        n = edge;
        f = if dark { f.max(n + 10.0) } else { f.min(n - 10.0) };
    } else if (50.0..60.0).contains(&f) {
        f = edge;
    }
    (n, f)
}

/// Nobody likes a dark yellow-green: it is made lighter.
fn liked(h: Hct) -> Hct {
    let bad = (90.0..=111.0).contains(&round(h.hue)) && round(h.chroma) > 16.0 && round(h.tone) < 65.0;
    if bad { Hct::new(h.hue, h.chroma, 70.0) } else { h }
}

/// Its neighbour: a sixth of the way round, counted in how warm or cold the colours on the way are.
fn beside(source: Hct) -> Hct {
    let warmth = |h: &Hct| {
        let l = Lab::of(h.colour);
        let hue = turned(atan2(l.b, l.a) * 180.0 / PI);
        -0.5 + 0.02 * pow(hypot(l.a, l.b), 1.07) * cos(turned(hue - 50.0) * PI / 180.0)
    };
    let round_: Vec<Hct> = (0..=360).map(|h| Hct::new(h as f64, source.chroma, source.tone)).collect();
    let mut t: Vec<f64> = round_.iter().map(warmth).collect();
    let own = warmth(&source);
    let (low, high) = t.iter().fold((own, own), |(a, b), v| (a.min(*v), b.max(*v)));
    t.iter_mut().for_each(|v| *v = if high == low { 0.5 } else { (*v - low) / (high - low) });
    let first = round(source.hue) as usize;
    let whole: f64 = {
        let mut last = t[first];
        (0..360).map(|i| fabs(core::mem::replace(&mut last, t[(first + i) % 360]) - t[(first + i) % 360])).sum()
    };
    let (mut last, mut gone) = (t[first], 0.0);
    for i in 1..=360 {
        let v = t[(first + i) % 360];
        gone += fabs(v - last);
        last = v;
        if gone >= whole / 6.0 {
            return round_[(first + i) % 360];
        }
    }
    round_[first % 360]
}

/// How far to go for the chroma wanted. What is missing is counted in whole steps, as the original does.
fn richest(hue: f64, chroma: f64, tone: f64, darker: bool) -> f64 {
    let mut answer = tone;
    let mut best = Hct::new(hue, chroma, tone);
    let mut peak = best.chroma;
    let short = |h: &Hct| (h.chroma - chroma) as i32;
    while best.chroma < chroma {
        answer += if darker { -1.0 } else { 1.0 };
        let h = Hct::new(hue, chroma, answer);
        if peak > h.chroma || short(&h) == 0 {
            break;
        }
        if short(&h).abs() < short(&best).abs() {
            best = h;
        }
        peak = peak.max(h.chroma);
    }
    answer
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Content,
    TonalSpot,
    FruitSalad,
    Rainbow,
    Monochrome,
}

/// Every role, in the order of `Palette::all`.
pub fn roles(px: &[u32], kind: Kind, dark: bool) -> [u32; 20] {
    let source = Hct::of(seed(px));
    let (h, c) = (source.hue, source.chroma);
    // Hue and chroma of the accents, of what is neutral and of what is nearly.
    let [one, two, three, plain, tinted]: [(f64, f64); 5] = match kind {
        Kind::Content => {
            let b = liked(beside(source));
            [(h, c), (h, (c - 32.0).max(c * 0.5)), (b.hue, b.chroma), (h, c / 8.0), (h, c / 8.0 + 4.0)]
        }
        Kind::TonalSpot => [(h, 36.0), (h, 16.0), (turned(h + 60.0), 24.0), (h, 6.0), (h, 8.0)],
        Kind::FruitSalad => [(turned(h - 50.0), 48.0), (turned(h - 50.0), 36.0), (h, 36.0), (h, 10.0), (h, 16.0)],
        Kind::Rainbow => [(h, 48.0), (h, 16.0), (turned(h + 60.0), 24.0), (h, 0.0), (h, 0.0)],
        Kind::Monochrome => [(h, 0.0); 5],
    };
    let (grey, own) = (kind == Kind::Monochrome, kind == Kind::Content);
    let mode = |d: f64, l: f64| if dark { d } else { l };
    let high = mode(24.0, 87.0);
    let get = |p: (f64, f64), tone: f64| solve(p.0, p.1, tone);
    // An accent, what is read on it, its container, what is read on that: `raw` and `ons` before they are set right.
    let four = |p: (f64, f64), accent: f64, on: f64, raw: f64, on_raw: f64| {
        let on_raw = if own { over(raw, 4.5) } else { on_raw };
        let (n, f) = pair(raw, accent, dark);
        [get(p, f), get(p, read(f, on, 7.0)), get(p, n), get(p, read(n, on_raw, 4.5))]
    };
    let raw = mode(30.0, 90.0);
    let on_raw = mode(90.0, 30.0);
    let a = if grey {
        four(one, mode(100.0, 0.0), mode(10.0, 90.0), mode(85.0, 25.0), mode(0.0, 100.0))
    } else {
        four(one, mode(80.0, 40.0), mode(20.0, 100.0), if own { source.tone } else { raw }, on_raw)
    };
    let b = if grey {
        four(two, mode(80.0, 40.0), mode(10.0, 100.0), mode(30.0, 85.0), mode(90.0, 10.0))
    } else {
        four(two, mode(80.0, 40.0), mode(20.0, 100.0), if own { richest(two.0, two.1, raw, !dark) } else { raw }, on_raw)
    };
    let c = if grey {
        four(three, mode(90.0, 25.0), mode(10.0, 90.0), mode(60.0, 49.0), mode(0.0, 100.0))
    } else {
        four(three, mode(80.0, 40.0), mode(20.0, 100.0), if own { liked(Hct::of(get(three, source.tone))).tone } else { raw }, on_raw)
    };
    let e = pair(raw, mode(80.0, 40.0), dark).1;
    let red = (25.0, 84.0);
    [
        a[0],
        a[1],
        a[2],
        a[3],
        b[0],
        b[1],
        b[2],
        b[3],
        c[0],
        c[1],
        get(red, e),
        get(red, read(e, mode(20.0, 100.0), 7.0)),
        get(plain, mode(6.0, 98.0)),
        get(plain, read(high, mode(90.0, 10.0), 7.0)),
        get(tinted, read(high, mode(80.0, 30.0), 4.5)),
        get(plain, mode(10.0, 96.0)),
        get(plain, mode(12.0, 94.0)),
        get(tinted, mode(30.0, 80.0)),
        c[2],
        c[3],
    ]
}
