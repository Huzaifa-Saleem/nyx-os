//! Styling for layout nodes, and the [`Node`] tree itself.

use crate::geometry::{Axis, Edges};

/// How a node is sized along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// Size to content (leaves use their intrinsic size).
    Auto,
    /// A fixed outer (border-box) size in logical pixels.
    Fixed(f32),
    /// Grow to share remaining main-axis space, weighted by this factor.
    Flex(f32),
}

impl Default for Size {
    fn default() -> Self {
        Size::Auto
    }
}

/// Alignment of children. Main-axis honors all variants; cross-axis honors
/// `Start`/`Center`/`End`/`Stretch` (space-* fall back to `Start`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
    SpaceBetween,
    SpaceAround,
}

impl Default for Align {
    fn default() -> Self {
        Align::Start
    }
}

/// The style applied to a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub axis: Axis,
    pub width: Size,
    pub height: Size,
    pub padding: Edges,
    pub gap: f32,
    /// Main-axis distribution (justify-content).
    pub main_align: Align,
    /// Cross-axis alignment (align-items).
    pub cross_align: Align,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            axis: Axis::Row,
            width: Size::Auto,
            height: Size::Auto,
            padding: Edges::default(),
            gap: 0.0,
            main_align: Align::Start,
            cross_align: Align::Start,
        }
    }
}

impl Style {
    pub fn row() -> Self {
        Style { axis: Axis::Row, ..Default::default() }
    }
    pub fn column() -> Self {
        Style { axis: Axis::Column, ..Default::default() }
    }
    pub fn width(mut self, s: Size) -> Self {
        self.width = s;
        self
    }
    pub fn height(mut self, s: Size) -> Self {
        self.height = s;
        self
    }
    pub fn gap(mut self, g: f32) -> Self {
        self.gap = g;
        self
    }
    pub fn padding(mut self, p: Edges) -> Self {
        self.padding = p;
        self
    }
    pub fn main_align(mut self, a: Align) -> Self {
        self.main_align = a;
        self
    }
    pub fn cross_align(mut self, a: Align) -> Self {
        self.cross_align = a;
        self
    }

    /// The `Size` governing this node's main axis, given its own flow `axis`.
    pub fn main_size(&self) -> Size {
        self.size_along(self.axis)
    }
    pub fn cross_size(&self) -> Size {
        self.size_cross_of(self.axis)
    }

    /// The `Size` on the given `axis` (used when a *parent* lays this node out
    /// along the parent's flow axis).
    pub fn size_along(&self, axis: Axis) -> Size {
        match axis {
            Axis::Row => self.width,
            Axis::Column => self.height,
        }
    }
    /// The `Size` on the axis perpendicular to `axis`.
    pub fn size_cross_of(&self, axis: Axis) -> Size {
        match axis {
            Axis::Row => self.height,
            Axis::Column => self.width,
        }
    }
}

/// A node in the UI tree: a style, optional intrinsic (content) size for
/// leaves, an optional key for lookups, and children.
#[derive(Clone, Debug)]
pub struct Node {
    pub style: Style,
    /// Intrinsic content size `(w, h)` — meaningful for leaves.
    pub intrinsic: (f32, f32),
    pub key: Option<String>,
    pub children: Vec<Node>,
}

impl Node {
    /// A container with the given style and children.
    pub fn new(style: Style, children: Vec<Node>) -> Self {
        Node { style, intrinsic: (0.0, 0.0), key: None, children }
    }

    /// A leaf with an intrinsic content size.
    pub fn leaf(w: f32, h: f32) -> Self {
        Node {
            style: Style::default(),
            intrinsic: (w, h),
            key: None,
            children: Vec::new(),
        }
    }

    /// A leaf that grows to fill main-axis space.
    pub fn spacer() -> Self {
        Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0)).height(Size::Flex(1.0)))
    }

    pub fn styled(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn key(mut self, k: impl Into<String>) -> Self {
        self.key = Some(k.into());
        self
    }

    pub fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }
}
