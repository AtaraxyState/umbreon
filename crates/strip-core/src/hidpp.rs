//! The part of HID++ that says how full a wireless Logitech mouse or keyboard is. Questions and answers only, no device.
//!
//! A device is a list of features, each with a public number and, on that device, a place. One asks feature 0 where a
//! feature is, then asks the feature itself. Everyone who listens hears every answer, so ours carry a mark.

/// The mark of our questions. Logitech's program uses others.
const OURS: u8 = 0xD;
pub const NAME: u16 = 0x0005;
/// Two ways to tell a level, by age.
pub const LEVEL: u16 = 0x1000;
pub const UNIFIED: u16 = 0x1004;
/// The numbers a receiver gives its devices, and that of a device on a cable.
pub const WHO: [u8; 7] = [1, 2, 3, 4, 5, 6, 0xFF];

/// A question to function `f` of the feature at `at`: 7 bytes of it are sent, or all 20 to a device that only takes `long` ones.
pub fn question(who: u8, at: u8, f: u8, what: [u8; 3], long: bool) -> [u8; 20] {
    let mut q = [0; 20];
    q[..7].copy_from_slice(&[0x10 + long as u8, who, at, f << 4 | OURS, what[0], what[1], what[2]]);
    q
}

/// Where is this feature?
pub fn place(who: u8, feature: u16, long: bool) -> [u8; 20] {
    question(who, 0, 0, [(feature >> 8) as u8, feature as u8, 0], long)
}

/// What a report answers to that question, if it does.
pub fn answer<'a>(report: &'a [u8], q: &[u8; 20]) -> Option<&'a [u8]> {
    (report.len() >= 7 && matches!(report[0], 0x10 | 0x11) && report[1..4] == q[1..4]).then(|| &report[4..])
}

/// The level in percent and whether it charges. `now` is the level known until then: some do not tell it while charging.
pub fn level(feature: u16, a: &[u8], now: Option<u8>) -> Option<(u8, bool)> {
    let known = Some(a[0]).filter(|v| (1..=100).contains(v));
    if feature == UNIFIED {
        // Without a percentage there are four steps.
        let step = [(8, 90), (4, 50), (2, 20), (1, 5)].into_iter().find(|s| a[1] & s.0 != 0).map(|s| s.1);
        return Some((known.or(step).or(now)?, matches!(a[2], 1 | 2)));
    }
    Some((known.or(now)?, matches!(a[2], 1 | 2 | 4)))
}

/// What Windows' path of one collection shares with the others of the same device.
pub fn device(path: &str) -> Option<(&str, &str)> {
    let (a, b) = path.split_once("&col")?;
    let b = b.split_once('#')?.1;
    let b = &b[..b.rfind('#')?];
    Some((a, &b[..b.rfind('&')?]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_device_many_paths() {
        let p = |c, n| format!(r"\\?\hid#vid_046d&pid_c53a&mi_02&col0{c}#8&1d3e2a1&0&000{n}#{{4d1e55b2-f16f-11cf-88cb-001111000030}}");
        let (one, two) = (p(1, 0), p(2, 1));
        assert_eq!(device(&one), Some((r"\\?\hid#vid_046d&pid_c53a&mi_02", "8&1d3e2a1&0")));
        assert_eq!(device(&one), device(&two));
        assert_eq!(device(r"\\?\hid#vid_0627&pid_0001#6&25ad3554&0&0000#{x}"), None);
    }

    #[test]
    fn asks_and_hears() {
        let q = place(1, UNIFIED, false);
        assert_eq!(q[..7], [0x10, 1, 0, 0x0D, 0x10, 0x04, 0]);
        let mut r = [0u8; 20];
        r[..6].copy_from_slice(&[0x11, 1, 0, 0x0D, 8, 0]);
        assert_eq!(answer(&r, &q).unwrap()[0], 8);
        // Somebody else's question, another device, an error of the receiver, something else.
        for (n, v) in [(3, 0x01), (1, 2), (2, 0x8F), (0, 0x20)] {
            let mut other = r;
            other[n] = v;
            assert!(answer(&other, &q).is_none());
        }
        assert!(answer(&[], &q).is_none());
        assert_eq!(question(0xFF, 8, 1, [0; 3], true)[..4], [0x11, 0xFF, 8, 0x1D]);
    }

    #[test]
    fn levels() {
        assert_eq!(level(UNIFIED, &[81, 4, 0, 0], None), Some((81, false)));
        assert_eq!(level(UNIFIED, &[81, 4, 1, 1], None), Some((81, true)));
        // Full, on its mat.
        assert_eq!(level(UNIFIED, &[100, 8, 3, 1], None), Some((100, false)));
        assert_eq!(level(UNIFIED, &[0, 2, 0, 0], None), Some((20, false)));
        assert_eq!(level(LEVEL, &[0, 0, 1, 0], Some(40)), Some((40, true)));
        assert_eq!(level(LEVEL, &[0, 0, 1, 0], None), None);
        assert_eq!(level(LEVEL, &[70, 50, 0, 0], None), Some((70, false)));
    }
}
