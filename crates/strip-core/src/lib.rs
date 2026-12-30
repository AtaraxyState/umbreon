//! The window layout as plain data and arithmetic. No OS calls. Only `world` allocates.
#![cfg_attr(not(test), no_std)]

#[cfg(feature = "world")]
extern crate alloc;

pub mod desk;
pub mod hidpp;
pub mod spring;
pub mod strip;
#[cfg(feature = "world")]
pub mod world;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }
    pub const fn at(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { l: x, t: y, r: x + w, b: y + h }
    }
    pub const fn w(&self) -> i32 {
        self.r - self.l
    }
    pub const fn h(&self) -> i32 {
        self.b - self.t
    }
    pub const fn overlap_x(&self, o: &Rect) -> i32 {
        let (l, r) = (if self.l > o.l { self.l } else { o.l }, if self.r < o.r { self.r } else { o.r });
        if r > l { r - l } else { 0 }
    }
    pub const fn overlap_y(&self, o: &Rect) -> i32 {
        let (t, b) = (if self.t > o.t { self.t } else { o.t }, if self.b < o.b { self.b } else { o.b });
        if b > t { b - t } else { 0 }
    }
    pub const fn hits(&self, o: &Rect) -> bool {
        self.overlap_x(o) > 0 && self.overlap_y(o) > 0
    }
    pub const fn has(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub const fn inset(&self, n: i32) -> Rect {
        Rect::new(self.l + n, self.t + n, self.r - n, self.b - n)
    }
    pub const fn shift(&self, x: i32, y: i32) -> Rect {
        Rect::new(self.l + x, self.t + y, self.r + x, self.b + y)
    }
    /// Squared distance between two rectangles, 0 when they touch.
    pub fn dist2(&self, o: &Rect) -> i64 {
        let dx = (o.l - self.r).max(self.l - o.r).max(0) as i64;
        let dy = (o.t - self.b).max(self.t - o.b).max(0) as i64;
        dx * dx + dy * dy
    }
}
