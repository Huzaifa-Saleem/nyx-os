//! Display and monitor arrangement model for the Nyx OS virtual desktop.
//!
//! This crate models a set of physical displays arranged into a single virtual
//! desktop. Each [`Display`] has a pixel [`Resolution`], a scale factor (e.g.
//! `2.0` for a HiDPI/"retina" panel), a refresh rate, and an `origin` placing
//! its top-left corner inside the virtual desktop coordinate space. A [`Layout`]
//! groups several displays, designates a primary, and supports hit-testing and
//! computing the union bounding rectangle of the whole desktop.
//!
//! All logic is pure and deterministic: there is no wall-clock, no randomness,
//! and no global state. Identifiers are supplied by the caller.
//!
//! # Example
//!
//! ```
//! use nyx_display::{Display, Layout, Resolution};
//!
//! // A 4K HiDPI primary at the origin (2.0 scale => 1920x1080 logical points).
//! let primary = Display::new(1, "Primary", Resolution::new(3840, 2160), 2.0, 60, (0, 0));
//! // A 1080p secondary to the right of the primary's logical extent.
//! let secondary = Display::new(2, "Side", Resolution::new(1920, 1080), 1.0, 60, (1920, 0));
//!
//! let mut layout = Layout::new(primary);
//! layout.add(secondary);
//!
//! assert_eq!(layout.primary().logical_size(), (1920, 1080));
//! // The virtual desktop spans both displays horizontally.
//! assert_eq!(layout.total_bounds(), (0, 0, 3840, 1080));
//! // A point at x=2500 falls on the secondary display.
//! assert_eq!(layout.display_at(2500, 100).map(|d| d.id), Some(2));
//! ```

#![forbid(unsafe_code)]

/// A pixel resolution measured in physical device pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    /// Width in physical pixels.
    pub w: u32,
    /// Height in physical pixels.
    pub h: u32,
}

impl Resolution {
    /// Creates a new [`Resolution`] from a width and height in physical pixels.
    pub fn new(w: u32, h: u32) -> Self {
        Resolution { w, h }
    }

    /// Returns the aspect ratio (`width / height`).
    ///
    /// Returns `None` when the height is `0`, avoiding a division by zero.
    pub fn aspect_ratio(&self) -> Option<f32> {
        if self.h == 0 {
            None
        } else {
            Some(self.w as f32 / self.h as f32)
        }
    }
}

/// A single physical display placed inside the virtual desktop.
///
/// The `origin` is the top-left corner of the display's *logical* rectangle in
/// the virtual desktop coordinate space (in logical points), which is how
/// windowing systems generally arrange multi-monitor setups.
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// Caller-assigned stable identifier.
    pub id: u32,
    /// Human-readable name (e.g. the model or connector).
    pub name: String,
    /// Native pixel resolution.
    pub resolution: Resolution,
    /// HiDPI scale factor (`2.0` means two physical pixels per logical point).
    pub scale: f32,
    /// Refresh rate in hertz.
    pub refresh_hz: u32,
    /// Top-left corner in virtual-desktop logical coordinates.
    pub origin: (i32, i32),
}

impl Display {
    /// Creates a new [`Display`].
    ///
    /// `name` accepts anything convertible into a `String`.
    pub fn new(
        id: u32,
        name: impl Into<String>,
        resolution: Resolution,
        scale: f32,
        refresh_hz: u32,
        origin: (i32, i32),
    ) -> Self {
        Display {
            id,
            name: name.into(),
            resolution,
            scale,
            refresh_hz,
            origin,
        }
    }

    /// Returns the effective scale, guaranteed to be positive and finite.
    ///
    /// A non-positive or non-finite scale would make coordinate math nonsensical,
    /// so it is clamped to `1.0` rather than panicking on bad input.
    fn effective_scale(&self) -> f32 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    /// Returns the logical size of the display in points (`physical / scale`).
    ///
    /// The result is rounded to the nearest integer. A non-positive or
    /// non-finite scale is treated as `1.0`.
    pub fn logical_size(&self) -> (u32, u32) {
        let s = self.effective_scale();
        let w = (self.resolution.w as f32 / s).round();
        let h = (self.resolution.h as f32 / s).round();
        (w as u32, h as u32)
    }

    /// Converts a physical-pixel point (relative to this display's top-left) to a
    /// logical point (relative to this display's top-left).
    pub fn physical_to_logical(&self, x: f32, y: f32) -> (f32, f32) {
        let s = self.effective_scale();
        (x / s, y / s)
    }

    /// Converts a logical point (relative to this display's top-left) to a
    /// physical-pixel point (relative to this display's top-left).
    pub fn logical_to_physical(&self, x: f32, y: f32) -> (f32, f32) {
        let s = self.effective_scale();
        (x * s, y * s)
    }

    /// Returns the display's logical bounds as `(x, y, width, height)` within the
    /// virtual desktop, where `(x, y)` is the [`origin`](Display::origin).
    pub fn logical_bounds(&self) -> (i32, i32, u32, u32) {
        let (w, h) = self.logical_size();
        (self.origin.0, self.origin.1, w, h)
    }

    /// Returns `true` if the virtual-desktop logical point `(gx, gy)` lies within
    /// this display's logical bounds.
    ///
    /// The left/top edges are inclusive and the right/bottom edges are exclusive,
    /// so adjacent displays never both claim the same point.
    pub fn contains(&self, gx: i32, gy: i32) -> bool {
        let (x, y, w, h) = self.logical_bounds();
        let right = x as i64 + w as i64;
        let bottom = y as i64 + h as i64;
        (gx as i64) >= (x as i64)
            && (gx as i64) < right
            && (gy as i64) >= (y as i64)
            && (gy as i64) < bottom
    }
}

/// A collection of displays forming a single virtual desktop with one primary.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    primary: Display,
    secondaries: Vec<Display>,
}

impl Layout {
    /// Creates a new layout containing a single primary display.
    pub fn new(primary: Display) -> Self {
        Layout {
            primary,
            secondaries: Vec::new(),
        }
    }

    /// Adds a secondary display to the layout.
    ///
    /// If a display with the same `id` already exists (primary or secondary) it
    /// is replaced and `true` is returned; otherwise the display is appended and
    /// `false` is returned.
    pub fn add(&mut self, display: Display) -> bool {
        if self.primary.id == display.id {
            self.primary = display;
            return true;
        }
        if let Some(existing) = self.secondaries.iter_mut().find(|d| d.id == display.id) {
            *existing = display;
            true
        } else {
            self.secondaries.push(display);
            false
        }
    }

    /// Returns a reference to the primary display.
    pub fn primary(&self) -> &Display {
        &self.primary
    }

    /// Makes the display with `id` the primary, demoting the old primary to a
    /// secondary. Returns `true` on success, or `false` if no display has `id`.
    pub fn set_primary(&mut self, id: u32) -> bool {
        if self.primary.id == id {
            return true;
        }
        if let Some(pos) = self.secondaries.iter().position(|d| d.id == id) {
            let new_primary = self.secondaries.remove(pos);
            let old_primary = std::mem::replace(&mut self.primary, new_primary);
            self.secondaries.push(old_primary);
            true
        } else {
            false
        }
    }

    /// Returns the number of displays in the layout (always at least one).
    pub fn len(&self) -> usize {
        1 + self.secondaries.len()
    }

    /// A layout always contains at least the primary, so this is never `true`.
    /// Provided to satisfy clippy and complement [`len`](Layout::len).
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Iterates over all displays, primary first, then secondaries in insertion
    /// order.
    pub fn displays(&self) -> impl Iterator<Item = &Display> {
        std::iter::once(&self.primary).chain(self.secondaries.iter())
    }

    /// Returns a reference to the display with the given `id`, if present.
    pub fn get(&self, id: u32) -> Option<&Display> {
        self.displays().find(|d| d.id == id)
    }

    /// Returns the union bounding rectangle of every display in the virtual
    /// desktop as `(x, y, width, height)` in logical coordinates.
    pub fn total_bounds(&self) -> (i32, i32, u32, u32) {
        let mut min_x = i64::MAX;
        let mut min_y = i64::MAX;
        let mut max_x = i64::MIN;
        let mut max_y = i64::MIN;

        for d in self.displays() {
            let (x, y, w, h) = d.logical_bounds();
            let left = x as i64;
            let top = y as i64;
            let right = left + w as i64;
            let bottom = top + h as i64;
            if left < min_x {
                min_x = left;
            }
            if top < min_y {
                min_y = top;
            }
            if right > max_x {
                max_x = right;
            }
            if bottom > max_y {
                max_y = bottom;
            }
        }

        let w = (max_x - min_x).max(0) as u32;
        let h = (max_y - min_y).max(0) as u32;
        (min_x as i32, min_y as i32, w, h)
    }

    /// Hit-tests a virtual-desktop logical point, returning the display under it.
    ///
    /// The primary is checked first so it wins any overlap; secondaries are then
    /// checked in insertion order. Returns `None` if the point lies outside every
    /// display.
    pub fn display_at(&self, global_x: i32, global_y: i32) -> Option<&Display> {
        self.displays().find(|d| d.contains(global_x, global_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retina_4k(id: u32, origin: (i32, i32)) -> Display {
        Display::new(id, "4K", Resolution::new(3840, 2160), 2.0, 60, origin)
    }

    #[test]
    fn aspect_ratio_basic() {
        let r = Resolution::new(1920, 1080);
        let ar = r.aspect_ratio().unwrap();
        assert!((ar - 16.0 / 9.0).abs() < 1e-6);
    }

    #[test]
    fn aspect_ratio_zero_height_is_none() {
        let r = Resolution::new(1920, 0);
        assert_eq!(r.aspect_ratio(), None);
    }

    #[test]
    fn logical_size_uses_scale() {
        let d = retina_4k(1, (0, 0));
        assert_eq!(d.logical_size(), (1920, 1080));

        let d1x = Display::new(2, "FHD", Resolution::new(1920, 1080), 1.0, 60, (0, 0));
        assert_eq!(d1x.logical_size(), (1920, 1080));
    }

    #[test]
    fn logical_size_handles_bad_scale() {
        // Non-positive scale falls back to 1.0 instead of producing inf/NaN.
        let d = Display::new(1, "Bad", Resolution::new(800, 600), 0.0, 60, (0, 0));
        assert_eq!(d.logical_size(), (800, 600));

        let neg = Display::new(2, "Neg", Resolution::new(800, 600), -2.0, 60, (0, 0));
        assert_eq!(neg.logical_size(), (800, 600));
    }

    #[test]
    fn point_conversions_round_trip() {
        let d = retina_4k(1, (0, 0));
        let (lx, ly) = d.physical_to_logical(200.0, 100.0);
        assert_eq!((lx, ly), (100.0, 50.0));
        let (px, py) = d.logical_to_physical(lx, ly);
        assert_eq!((px, py), (200.0, 100.0));
    }

    #[test]
    fn total_bounds_union_of_two_displays() {
        // Primary 4K@2x => 1920x1080 logical at (0,0); secondary FHD@1x at (1920,0).
        let primary = retina_4k(1, (0, 0));
        let secondary = Display::new(2, "Side", Resolution::new(1920, 1080), 1.0, 60, (1920, 0));
        let mut layout = Layout::new(primary);
        layout.add(secondary);
        assert_eq!(layout.total_bounds(), (0, 0, 3840, 1080));
    }

    #[test]
    fn total_bounds_with_negative_origin() {
        let primary = Display::new(1, "P", Resolution::new(1000, 1000), 1.0, 60, (0, 0));
        let left = Display::new(2, "L", Resolution::new(500, 500), 1.0, 60, (-500, -200));
        let mut layout = Layout::new(primary);
        layout.add(left);
        // Union spans x in [-500, 1000) and y in [-200, 1000).
        assert_eq!(layout.total_bounds(), (-500, -200, 1500, 1200));
    }

    #[test]
    fn display_at_hit_testing() {
        let primary = retina_4k(1, (0, 0));
        let secondary = Display::new(2, "Side", Resolution::new(1920, 1080), 1.0, 60, (1920, 0));
        let mut layout = Layout::new(primary);
        layout.add(secondary);

        assert_eq!(layout.display_at(100, 100).map(|d| d.id), Some(1));
        assert_eq!(layout.display_at(2500, 100).map(|d| d.id), Some(2));
        // Right edge of the primary is exclusive; x=1920 belongs to the secondary.
        assert_eq!(layout.display_at(1920, 0).map(|d| d.id), Some(2));
        // Outside everything.
        assert_eq!(layout.display_at(10_000, 10_000), None);
        assert_eq!(layout.display_at(-1, 0), None);
    }

    #[test]
    fn add_replaces_same_id() {
        let mut layout = Layout::new(retina_4k(1, (0, 0)));
        assert!(!layout.add(Display::new(2, "A", Resolution::new(800, 600), 1.0, 60, (0, 0))));
        assert_eq!(layout.len(), 2);
        // Re-adding id 2 replaces rather than duplicating.
        let replaced = layout.add(Display::new(2, "B", Resolution::new(640, 480), 1.0, 60, (0, 0)));
        assert!(replaced);
        assert_eq!(layout.len(), 2);
        assert_eq!(layout.get(2).map(|d| d.name.as_str()), Some("B"));
    }

    #[test]
    fn set_primary_swaps_roles() {
        let mut layout = Layout::new(retina_4k(1, (0, 0)));
        layout.add(Display::new(2, "Sec", Resolution::new(800, 600), 1.0, 60, (2000, 0)));
        assert_eq!(layout.primary().id, 1);

        assert!(layout.set_primary(2));
        assert_eq!(layout.primary().id, 2);
        // Old primary is still present as a secondary.
        assert!(layout.get(1).is_some());
        assert_eq!(layout.len(), 2);

        // Unknown id fails without changing state.
        assert!(!layout.set_primary(99));
        assert_eq!(layout.primary().id, 2);
    }

    #[test]
    fn displays_iterates_primary_first() {
        let mut layout = Layout::new(retina_4k(10, (0, 0)));
        layout.add(Display::new(20, "S", Resolution::new(800, 600), 1.0, 60, (2000, 0)));
        let ids: Vec<u32> = layout.displays().map(|d| d.id).collect();
        assert_eq!(ids, vec![10, 20]);
        assert!(!layout.is_empty());
    }
}
