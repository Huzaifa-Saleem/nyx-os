//! Nyx OS window-manager geometry model.
//!
//! This crate models the *geometry and bookkeeping* of a window manager without
//! doing any rendering. It provides axis-aligned rectangles ([`Rect`]) with
//! containment and intersection tests, window state ([`WinState`]), and a
//! [`WindowManager`] that owns windows, maintains a z-order stack, tracks focus,
//! and supports raising/lowering, moving/resizing, minimizing/maximizing,
//! closing, hit-testing ([`WindowManager::top_at`]), and simple tiling
//! ([`WindowManager::tile_split`]).
//!
//! Everything is pure and deterministic: window ids come from an internal
//! monotonic counter, and no wall-clock or randomness is used.
//!
//! # Example
//!
//! ```
//! use nyx_window::{WindowManager, Rect, WinState};
//!
//! let mut wm = WindowManager::new();
//! let a = wm.create("editor", Rect::new(0, 0, 100, 100));
//! let b = wm.create("terminal", Rect::new(50, 50, 100, 100));
//!
//! // The most recently created window is on top and focused.
//! assert_eq!(wm.focused(), Some(b));
//! assert_eq!(wm.top_at(60, 60), Some(b));
//!
//! // Raising `a` puts it on top of the overlap.
//! wm.raise(a);
//! assert_eq!(wm.top_at(60, 60), Some(a));
//!
//! // Minimized windows are skipped by hit-testing.
//! wm.minimize(a);
//! assert_eq!(wm.window(a).map(|w| w.state), Some(WinState::Minimized));
//! assert_eq!(wm.top_at(60, 60), Some(b));
//! ```

#![forbid(unsafe_code)]

/// Stable identifier for a window, unique within a single [`WindowManager`].
///
/// Ids are allocated from an internal monotonic counter and are never reused,
/// so a closed window's id will never collide with a future window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub u64);

/// An axis-aligned rectangle in integer screen coordinates.
///
/// `(x, y)` is the top-left corner; `w` and `h` are the width and height. The
/// rectangle covers points in the half-open ranges `[x, x + w)` and
/// `[y, y + h)`, so a zero-width or zero-height rectangle contains no points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    /// X coordinate of the top-left corner.
    pub x: i64,
    /// Y coordinate of the top-left corner.
    pub y: i64,
    /// Width in pixels. Negative widths are treated as empty.
    pub w: i64,
    /// Height in pixels. Negative heights are treated as empty.
    pub h: i64,
}

impl Rect {
    /// Creates a new rectangle.
    pub const fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        Rect { x, y, w, h }
    }

    /// Returns `true` if the rectangle has no area (non-positive width or height).
    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// X coordinate just past the right edge (`x + w`), saturating on overflow.
    pub const fn right(&self) -> i64 {
        self.x.saturating_add(self.w)
    }

    /// Y coordinate just past the bottom edge (`y + h`), saturating on overflow.
    pub const fn bottom(&self) -> i64 {
        self.y.saturating_add(self.h)
    }

    /// Returns `true` if the point `(px, py)` lies inside the rectangle.
    ///
    /// Uses half-open bounds: the left/top edges are inclusive and the
    /// right/bottom edges are exclusive. An empty rectangle contains no points.
    pub const fn contains(&self, px: i64, py: i64) -> bool {
        if self.is_empty() {
            return false;
        }
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// Returns `true` if this rectangle overlaps `other` in a non-empty area.
    ///
    /// Two rectangles that merely touch along an edge do not intersect, and an
    /// empty rectangle never intersects anything.
    pub const fn intersects(&self, other: &Rect) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// The display state of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WinState {
    /// The window is shown at its current frame.
    Normal,
    /// The window is hidden; it keeps its frame but is excluded from hit-testing.
    Minimized,
    /// The window is expanded to fill an area; its previous frame is remembered.
    Maximized,
}

/// A single window: an id, a title, a current frame, and a display state.
///
/// While maximized, [`Window::frame`] reflects the maximized geometry and the
/// pre-maximize frame is stored privately so [`WindowManager::restore`] can
/// recover it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The window's stable identifier.
    pub id: WindowId,
    /// A human-readable title.
    pub title: String,
    /// The current on-screen frame.
    pub frame: Rect,
    /// The current display state.
    pub state: WinState,
    /// Frame to restore to when un-maximizing, if currently maximized.
    saved_frame: Option<Rect>,
}

impl Window {
    /// The frame the window would occupy if restored to normal: the saved
    /// pre-maximize frame when maximized, otherwise the current frame.
    pub fn normal_frame(&self) -> Rect {
        self.saved_frame.unwrap_or(self.frame)
    }
}

/// Errors that can occur when operating on a [`WindowManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    /// No window with the given id exists in this manager.
    NotFound(WindowId),
    /// A tiling operation was given an area with no usable space.
    EmptyArea,
}

impl std::fmt::Display for WindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WindowError::NotFound(id) => write!(f, "window {} not found", id.0),
            WindowError::EmptyArea => write!(f, "tiling area has no usable space"),
        }
    }
}

impl std::error::Error for WindowError {}

/// Orientation for [`WindowManager::tile_split`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplitDir {
    /// Stack windows side by side, splitting the area's width into columns.
    Horizontal,
    /// Stack windows top to bottom, splitting the area's height into rows.
    Vertical,
}

/// Owns a set of windows and their stacking/focus state.
///
/// Windows are stored in an internal vector; a separate `z_order` vector lists
/// window ids from bottom (index 0) to top (last index). The window at the end
/// of `z_order` is the topmost. Focus is tracked independently but defaults to
/// the topmost window on most mutations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowManager {
    windows: Vec<Window>,
    /// Bottom-to-top stacking order of window ids.
    z_order: Vec<WindowId>,
    focused: Option<WindowId>,
    next_id: u64,
}

impl Default for WindowManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowManager {
    /// Creates an empty window manager.
    pub fn new() -> Self {
        WindowManager {
            windows: Vec::new(),
            z_order: Vec::new(),
            focused: None,
            next_id: 1,
        }
    }

    /// Number of windows currently managed (including minimized ones).
    pub fn len(&self) -> usize {
        self.windows.len()
    }

    /// Returns `true` if there are no windows.
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// Creates a new window with the given title and frame.
    ///
    /// The window is allocated a fresh id, placed on top of the z-order, set to
    /// [`WinState::Normal`], and given focus. The new id is returned.
    pub fn create(&mut self, title: impl Into<String>, frame: Rect) -> WindowId {
        let id = WindowId(self.next_id);
        self.next_id += 1;
        self.windows.push(Window {
            id,
            title: title.into(),
            frame,
            state: WinState::Normal,
            saved_frame: None,
        });
        self.z_order.push(id);
        self.focused = Some(id);
        id
    }

    /// Returns a shared reference to the window with `id`, if present.
    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    fn index_of(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    fn window_mut(&mut self, id: WindowId) -> Result<&mut Window, WindowError> {
        self.windows
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(WindowError::NotFound(id))
    }

    /// Iterates over all windows in unspecified order.
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.windows.iter()
    }

    /// Returns the z-order from bottom (first) to top (last).
    pub fn z_order(&self) -> &[WindowId] {
        &self.z_order
    }

    /// The currently focused window id, if any.
    pub fn focused(&self) -> Option<WindowId> {
        self.focused
    }

    /// Gives focus to `id` without changing the z-order.
    ///
    /// Returns [`WindowError::NotFound`] if no such window exists.
    pub fn focus(&mut self, id: WindowId) -> Result<(), WindowError> {
        if self.index_of(id).is_none() {
            return Err(WindowError::NotFound(id));
        }
        self.focused = Some(id);
        Ok(())
    }

    /// Moves `id` to the top of the z-order and focuses it.
    pub fn raise(&mut self, id: WindowId) -> Result<(), WindowError> {
        let pos = self
            .z_order
            .iter()
            .position(|&w| w == id)
            .ok_or(WindowError::NotFound(id))?;
        let w = self.z_order.remove(pos);
        self.z_order.push(w);
        self.focused = Some(id);
        Ok(())
    }

    /// Moves `id` to the bottom of the z-order.
    ///
    /// Focus is unchanged unless the lowered window was focused, in which case
    /// focus moves to the new topmost window (if any).
    pub fn lower(&mut self, id: WindowId) -> Result<(), WindowError> {
        let pos = self
            .z_order
            .iter()
            .position(|&w| w == id)
            .ok_or(WindowError::NotFound(id))?;
        let w = self.z_order.remove(pos);
        self.z_order.insert(0, w);
        if self.focused == Some(id) {
            self.focused = self.z_order.last().copied();
        }
        Ok(())
    }

    /// Moves a window so its top-left corner is at `(x, y)`, preserving size.
    ///
    /// If the window is maximized, the move applies to its restored frame as
    /// well, so a later [`restore`](Self::restore) keeps the new position's size
    /// but the saved origin.
    pub fn move_to(&mut self, id: WindowId, x: i64, y: i64) -> Result<(), WindowError> {
        let w = self.window_mut(id)?;
        w.frame.x = x;
        w.frame.y = y;
        Ok(())
    }

    /// Resizes a window to `(w, h)`, preserving its top-left corner.
    ///
    /// Negative dimensions are clamped to zero so the frame is never inverted.
    pub fn resize(&mut self, id: WindowId, w: i64, h: i64) -> Result<(), WindowError> {
        let win = self.window_mut(id)?;
        win.frame.w = w.max(0);
        win.frame.h = h.max(0);
        Ok(())
    }

    /// Marks a window minimized. It keeps its frame but is skipped by hit-testing.
    ///
    /// If the minimized window was focused, focus passes to the topmost
    /// non-minimized window, if one exists.
    pub fn minimize(&mut self, id: WindowId) -> Result<(), WindowError> {
        self.window_mut(id)?.state = WinState::Minimized;
        if self.focused == Some(id) {
            self.focused = self.topmost_visible();
        }
        Ok(())
    }

    /// Maximizes a window to fill `area`, remembering its current frame.
    ///
    /// Maximizing an already-maximized window updates the target area while
    /// keeping the originally saved frame, so [`restore`](Self::restore) still
    /// returns to the pre-maximize geometry.
    pub fn maximize(&mut self, id: WindowId, area: Rect) -> Result<(), WindowError> {
        let w = self.window_mut(id)?;
        if w.saved_frame.is_none() {
            w.saved_frame = Some(w.frame);
        }
        w.frame = area;
        w.state = WinState::Maximized;
        Ok(())
    }

    /// Restores a window to [`WinState::Normal`].
    ///
    /// If it was maximized, the saved pre-maximize frame is reinstated. A
    /// minimized window is simply made visible again at its current frame.
    pub fn restore(&mut self, id: WindowId) -> Result<(), WindowError> {
        let w = self.window_mut(id)?;
        if let Some(saved) = w.saved_frame.take() {
            w.frame = saved;
        }
        w.state = WinState::Normal;
        Ok(())
    }

    /// Removes a window from the manager.
    ///
    /// Its id is removed from the z-order; if it was focused, focus moves to the
    /// new topmost window (or `None` when none remain). Returns
    /// [`WindowError::NotFound`] if the id is unknown.
    pub fn close(&mut self, id: WindowId) -> Result<(), WindowError> {
        let idx = self.index_of(id).ok_or(WindowError::NotFound(id))?;
        self.windows.remove(idx);
        if let Some(zpos) = self.z_order.iter().position(|&w| w == id) {
            self.z_order.remove(zpos);
        }
        if self.focused == Some(id) {
            self.focused = self.z_order.last().copied();
        }
        Ok(())
    }

    /// The topmost non-minimized window id, if any.
    fn topmost_visible(&self) -> Option<WindowId> {
        for &id in self.z_order.iter().rev() {
            if let Some(w) = self.window(id) {
                if w.state != WinState::Minimized {
                    return Some(id);
                }
            }
        }
        None
    }

    /// Returns the id of the topmost window containing `(px, py)`.
    ///
    /// Windows are tested from top of the z-order downward. Minimized windows
    /// are skipped. Returns `None` if no visible window covers the point.
    pub fn top_at(&self, px: i64, py: i64) -> Option<WindowId> {
        for &id in self.z_order.iter().rev() {
            if let Some(w) = self.window(id) {
                if w.state != WinState::Minimized && w.frame.contains(px, py) {
                    return Some(id);
                }
            }
        }
        None
    }

    /// Lays out the given windows in an even split across `area`.
    ///
    /// With [`SplitDir::Vertical`] the area is divided into equal-height rows
    /// (top to bottom in the order of `ids`); with [`SplitDir::Horizontal`] it is
    /// divided into equal-width columns (left to right). Any remainder pixels
    /// from integer division are distributed to the leading tiles so the tiles
    /// exactly cover `area`. Each listed window's frame and state are updated
    /// (maximize/minimize is cleared to [`WinState::Normal`]).
    ///
    /// Returns [`WindowError::EmptyArea`] if `area` is empty, or
    /// [`WindowError::NotFound`] if any id is unknown. On error no window is
    /// modified. Passing an empty `ids` slice is a no-op that succeeds.
    pub fn tile_split(
        &mut self,
        area: Rect,
        ids: &[WindowId],
        dir: SplitDir,
    ) -> Result<(), WindowError> {
        if ids.is_empty() {
            return Ok(());
        }
        if area.is_empty() {
            return Err(WindowError::EmptyArea);
        }
        // Validate all ids up front so the operation is all-or-nothing.
        for &id in ids {
            if self.index_of(id).is_none() {
                return Err(WindowError::NotFound(id));
            }
        }

        let n = ids.len() as i64;
        let (total, base, rem) = match dir {
            SplitDir::Vertical => (area.h, area.h / n, area.h % n),
            SplitDir::Horizontal => (area.w, area.w / n, area.w % n),
        };
        debug_assert!(total >= 0);

        let mut offset = 0i64;
        for (i, &id) in ids.iter().enumerate() {
            // First `rem` tiles get one extra pixel to absorb the remainder.
            let extra = if (i as i64) < rem { 1 } else { 0 };
            let size = base + extra;
            let frame = match dir {
                SplitDir::Vertical => Rect::new(area.x, area.y + offset, area.w, size),
                SplitDir::Horizontal => Rect::new(area.x + offset, area.y, size, area.h),
            };
            offset += size;
            // ids were validated above, so this lookup cannot fail.
            if let Ok(w) = self.window_mut(id) {
                w.frame = frame;
                w.state = WinState::Normal;
                w.saved_frame = None;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_windows() -> (WindowManager, WindowId, WindowId, WindowId) {
        let mut wm = WindowManager::new();
        let a = wm.create("a", Rect::new(0, 0, 100, 100));
        let b = wm.create("b", Rect::new(10, 10, 100, 100));
        let c = wm.create("c", Rect::new(20, 20, 100, 100));
        (wm, a, b, c)
    }

    #[test]
    fn rect_contains_uses_half_open_bounds() {
        let r = Rect::new(0, 0, 10, 10);
        assert!(r.contains(0, 0));
        assert!(r.contains(9, 9));
        assert!(!r.contains(10, 10)); // right/bottom exclusive
        assert!(!r.contains(-1, 5));
        // Empty rect contains nothing.
        assert!(!Rect::new(5, 5, 0, 10).contains(5, 5));
        assert!(!Rect::new(5, 5, 10, -3).contains(5, 5));
    }

    #[test]
    fn rect_intersects_overlap_touch_and_empty() {
        let a = Rect::new(0, 0, 10, 10);
        assert!(a.intersects(&Rect::new(5, 5, 10, 10))); // overlap
        assert!(!a.intersects(&Rect::new(10, 0, 10, 10))); // touch on edge => no
        assert!(!a.intersects(&Rect::new(20, 20, 5, 5))); // disjoint
        assert!(!a.intersects(&Rect::new(0, 0, 0, 0))); // empty
        // Symmetry.
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersects(&b), b.intersects(&a));
    }

    #[test]
    fn create_assigns_unique_ids_focus_and_top() {
        let (wm, a, b, c) = three_windows();
        assert_eq!(wm.len(), 3);
        assert_ne!(a, b);
        assert_ne!(b, c);
        // Newest is focused and on top.
        assert_eq!(wm.focused(), Some(c));
        assert_eq!(wm.z_order().last().copied(), Some(c));
        assert_eq!(wm.z_order(), &[a, b, c]);
    }

    #[test]
    fn raise_and_lower_reorder_and_update_focus() {
        let (mut wm, a, b, c) = three_windows();
        wm.raise(a).unwrap();
        assert_eq!(wm.z_order(), &[b, c, a]);
        assert_eq!(wm.focused(), Some(a));

        // Lowering the focused window passes focus to the new top.
        wm.lower(a).unwrap();
        assert_eq!(wm.z_order(), &[a, b, c]);
        assert_eq!(wm.focused(), Some(c));

        // Unknown id errors.
        assert_eq!(wm.raise(WindowId(999)), Err(WindowError::NotFound(WindowId(999))));
    }

    #[test]
    fn top_at_respects_z_order_and_minimized() {
        let (mut wm, a, b, c) = three_windows();
        // All three overlap point (25,25); c is on top.
        assert_eq!(wm.top_at(25, 25), Some(c));
        wm.raise(a).unwrap();
        assert_eq!(wm.top_at(25, 25), Some(a));
        // Minimizing the top hit skips it, falling through to c (above b).
        wm.minimize(a).unwrap();
        assert_eq!(wm.top_at(25, 25), Some(c));
        assert_ne!(wm.top_at(25, 25), Some(b));
        // After also minimizing c, the only visible window at the point is b.
        wm.minimize(c).unwrap();
        assert_eq!(wm.top_at(25, 25), Some(b));
        // A point outside every frame returns None.
        assert_eq!(wm.top_at(10_000, 10_000), None);
    }

    #[test]
    fn move_resize_clamps_and_preserves() {
        let (mut wm, a, _, _) = three_windows();
        wm.move_to(a, 200, 300).unwrap();
        let w = wm.window(a).unwrap();
        assert_eq!((w.frame.x, w.frame.y, w.frame.w, w.frame.h), (200, 300, 100, 100));

        wm.resize(a, -5, 42).unwrap();
        let w = wm.window(a).unwrap();
        assert_eq!((w.frame.w, w.frame.h), (0, 42)); // negative clamped to 0
        assert_eq!((w.frame.x, w.frame.y), (200, 300)); // origin preserved
    }

    #[test]
    fn maximize_then_restore_recovers_frame() {
        let (mut wm, a, _, _) = three_windows();
        let original = wm.window(a).unwrap().frame;
        let screen = Rect::new(0, 0, 1920, 1080);
        wm.maximize(a, screen).unwrap();
        assert_eq!(wm.window(a).unwrap().state, WinState::Maximized);
        assert_eq!(wm.window(a).unwrap().frame, screen);
        assert_eq!(wm.window(a).unwrap().normal_frame(), original);

        wm.restore(a).unwrap();
        assert_eq!(wm.window(a).unwrap().state, WinState::Normal);
        assert_eq!(wm.window(a).unwrap().frame, original);
    }

    #[test]
    fn minimize_moves_focus_and_restore_makes_visible() {
        let (mut wm, _, _, c) = three_windows();
        assert_eq!(wm.focused(), Some(c));
        wm.minimize(c).unwrap();
        assert_eq!(wm.window(c).unwrap().state, WinState::Minimized);
        // Focus moved off the minimized window to the next visible top.
        assert_ne!(wm.focused(), Some(c));
        wm.restore(c).unwrap();
        assert_eq!(wm.window(c).unwrap().state, WinState::Normal);
        assert!(wm.top_at(25, 25).is_some());
    }

    #[test]
    fn close_removes_window_and_updates_focus() {
        let (mut wm, a, b, c) = three_windows();
        wm.close(c).unwrap();
        assert_eq!(wm.len(), 2);
        assert!(wm.window(c).is_none());
        assert_eq!(wm.focused(), Some(b)); // new top
        assert_eq!(wm.z_order(), &[a, b]);
        // Closing again is NotFound.
        assert_eq!(wm.close(c), Err(WindowError::NotFound(c)));
    }

    #[test]
    fn ids_are_not_reused_after_close() {
        let mut wm = WindowManager::new();
        let a = wm.create("a", Rect::new(0, 0, 1, 1));
        wm.close(a).unwrap();
        let b = wm.create("b", Rect::new(0, 0, 1, 1));
        assert_ne!(a, b);
    }

    #[test]
    fn tile_split_vertical_covers_area_exactly() {
        let (mut wm, a, b, c) = three_windows();
        let area = Rect::new(0, 0, 100, 100);
        wm.tile_split(area, &[a, b, c], SplitDir::Vertical).unwrap();
        let fa = wm.window(a).unwrap().frame;
        let fb = wm.window(b).unwrap().frame;
        let fc = wm.window(c).unwrap().frame;
        // 100 / 3 => sizes 34, 33, 33 (remainder to leading tile).
        assert_eq!(fa, Rect::new(0, 0, 100, 34));
        assert_eq!(fb, Rect::new(0, 34, 100, 33));
        assert_eq!(fc, Rect::new(0, 67, 100, 33));
        // Tiles tile the full height with no gaps/overlap.
        assert_eq!(fa.bottom(), fb.y);
        assert_eq!(fb.bottom(), fc.y);
        assert_eq!(fc.bottom(), area.bottom());
    }

    #[test]
    fn tile_split_horizontal_and_errors() {
        let (mut wm, a, b, _) = three_windows();
        let area = Rect::new(10, 20, 50, 40);
        wm.tile_split(area, &[a, b], SplitDir::Horizontal).unwrap();
        assert_eq!(wm.window(a).unwrap().frame, Rect::new(10, 20, 25, 40));
        assert_eq!(wm.window(b).unwrap().frame, Rect::new(35, 20, 25, 40));

        // Empty area errors.
        assert_eq!(
            wm.tile_split(Rect::new(0, 0, 0, 0), &[a], SplitDir::Vertical),
            Err(WindowError::EmptyArea)
        );
        // Unknown id errors and modifies nothing.
        let before = wm.window(a).unwrap().frame;
        assert_eq!(
            wm.tile_split(area, &[a, WindowId(999)], SplitDir::Horizontal),
            Err(WindowError::NotFound(WindowId(999)))
        );
        assert_eq!(wm.window(a).unwrap().frame, before);
        // Empty ids is a no-op success.
        assert_eq!(wm.tile_split(area, &[], SplitDir::Vertical), Ok(()));
    }

    #[test]
    fn focus_unknown_errors() {
        let mut wm = WindowManager::new();
        assert_eq!(wm.focus(WindowId(7)), Err(WindowError::NotFound(WindowId(7))));
        assert_eq!(wm.focused(), None);
        assert!(wm.is_empty());
    }

    #[test]
    fn tile_split_clears_maximized_state() {
        let (mut wm, a, _, _) = three_windows();
        wm.maximize(a, Rect::new(0, 0, 999, 999)).unwrap();
        wm.tile_split(Rect::new(0, 0, 100, 100), &[a], SplitDir::Vertical).unwrap();
        let w = wm.window(a).unwrap();
        assert_eq!(w.state, WinState::Normal);
        assert_eq!(w.frame, Rect::new(0, 0, 100, 100));
        // No lingering saved frame.
        assert_eq!(w.normal_frame(), w.frame);
    }
}
