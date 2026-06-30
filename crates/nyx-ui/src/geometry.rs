//! Geometry primitives and the main/cross axis abstraction that lets the
//! layout code be written once and work for both row and column flow.

/// An axis-aligned rectangle in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Shrink by per-side insets, clamping to non-negative size.
    pub fn inset(&self, e: Edges) -> Rect {
        Rect {
            x: self.x + e.left,
            y: self.y + e.top,
            w: (self.w - e.left - e.right).max(0.0),
            h: (self.h - e.top - e.bottom).max(0.0),
        }
    }
}

/// Per-side spacing (padding / margin).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub fn all(v: f32) -> Self {
        Edges { top: v, right: v, bottom: v, left: v }
    }
    /// `v` vertical (top/bottom), `h` horizontal (left/right).
    pub fn symmetric(v: f32, h: f32) -> Self {
        Edges { top: v, right: h, bottom: v, left: h }
    }
}

/// Layout flow direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Column,
}

impl Axis {
    /// The main-axis component of a `(w, h)` pair.
    pub fn main(self, size: (f32, f32)) -> f32 {
        match self {
            Axis::Row => size.0,
            Axis::Column => size.1,
        }
    }
    /// The cross-axis component of a `(w, h)` pair.
    pub fn cross(self, size: (f32, f32)) -> f32 {
        match self {
            Axis::Row => size.1,
            Axis::Column => size.0,
        }
    }
    /// Build a `Rect` from main/cross positions and sizes.
    pub fn rect(self, main_pos: f32, cross_pos: f32, main_size: f32, cross_size: f32) -> Rect {
        match self {
            Axis::Row => Rect::new(main_pos, cross_pos, main_size, cross_size),
            Axis::Column => Rect::new(cross_pos, main_pos, cross_size, main_size),
        }
    }
    /// Main-axis padding sum for some edges.
    pub fn main_pad(self, e: Edges) -> f32 {
        match self {
            Axis::Row => e.left + e.right,
            Axis::Column => e.top + e.bottom,
        }
    }
    pub fn cross_pad(self, e: Edges) -> f32 {
        match self {
            Axis::Row => e.top + e.bottom,
            Axis::Column => e.left + e.right,
        }
    }
}
