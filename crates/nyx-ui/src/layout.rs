//! The layout solver: a single-pass, flexbox-inspired algorithm that turns a
//! [`Node`] tree plus an available [`Rect`] into a tree of computed boxes.
//!
//! Model (simplified but coherent):
//! - Each node flows its children along its `axis` (row or column).
//! - A child's main-axis base size is its `Fixed` value, its measured content
//!   for `Auto`, or `0` for `Flex` (which then grows to share leftover space
//!   by weight).
//! - `main_align` distributes leftover main space; `cross_align` positions and
//!   optionally stretches children on the cross axis.

use crate::geometry::{Axis, Rect};
use crate::style::{Align, Node, Size};

/// A computed layout box: an absolute rect, the source node's key, and the
/// laid-out children.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutBox {
    pub rect: Rect,
    pub key: Option<String>,
    pub children: Vec<LayoutBox>,
}

impl LayoutBox {
    /// Find the first box with the given key (depth-first).
    pub fn find(&self, key: &str) -> Option<&LayoutBox> {
        if self.key.as_deref() == Some(key) {
            return Some(self);
        }
        for c in &self.children {
            if let Some(b) = c.find(key) {
                return Some(b);
            }
        }
        None
    }

    /// Visit this box and all descendants.
    pub fn walk(&self, f: &mut impl FnMut(&LayoutBox)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    /// Total number of boxes in the subtree (including self).
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|c| c.count()).sum::<usize>()
    }
}

impl Node {
    /// Lay this node out within `area`, returning the computed box tree.
    pub fn layout(&self, area: Rect) -> LayoutBox {
        compute(self, area)
    }
}

/// The natural (content) outer size of a node, ignoring flex growth.
pub fn measure(node: &Node) -> (f32, f32) {
    let st = &node.style;
    let pad = st.padding;
    if node.is_leaf() {
        let w = match st.width {
            Size::Fixed(v) => v,
            _ => node.intrinsic.0 + pad.left + pad.right,
        };
        let h = match st.height {
            Size::Fixed(v) => v,
            _ => node.intrinsic.1 + pad.top + pad.bottom,
        };
        return (w, h);
    }

    let axis = st.axis;
    let n = node.children.len();
    let mut main_content = 0.0;
    let mut cross_content = 0.0_f32;
    for c in &node.children {
        let cs = measure(c);
        main_content += axis.main(cs);
        cross_content = cross_content.max(axis.cross(cs));
    }
    if n > 1 {
        main_content += st.gap * (n as f32 - 1.0);
    }
    let node_main = match st.main_size() {
        Size::Fixed(v) => v,
        _ => main_content + axis.main_pad(pad),
    };
    let node_cross = match st.cross_size() {
        Size::Fixed(v) => v,
        _ => cross_content + axis.cross_pad(pad),
    };
    match axis {
        Axis::Row => (node_main, node_cross),
        Axis::Column => (node_cross, node_main),
    }
}

fn compute(node: &Node, area: Rect) -> LayoutBox {
    if node.is_leaf() {
        return LayoutBox {
            rect: area,
            key: node.key.clone(),
            children: Vec::new(),
        };
    }

    let st = &node.style;
    let axis = st.axis;
    let content = area.inset(st.padding);
    let n = node.children.len();

    let content_main = axis.main((content.w, content.h));
    let content_cross = axis.cross((content.w, content.h));
    let content_main_start = axis.main((content.x, content.y));
    let content_cross_start = axis.cross((content.x, content.y));

    // Base main-axis sizes + flex weights.
    let mut bases = Vec::with_capacity(n);
    let mut flexes = Vec::with_capacity(n);
    for c in &node.children {
        let dim = c.style.size_along(axis);
        let base = match dim {
            Size::Fixed(v) => v,
            Size::Flex(_) => 0.0,
            Size::Auto => axis.main(measure(c)),
        };
        let flex = match dim {
            Size::Flex(g) => g.max(0.0),
            _ => 0.0,
        };
        bases.push(base);
        flexes.push(flex);
    }

    let total_gap = if n > 1 { st.gap * (n as f32 - 1.0) } else { 0.0 };
    let sum_base: f32 = bases.iter().sum();
    let total_flex: f32 = flexes.iter().sum();
    let free = content_main - sum_base - total_gap;

    let mut mains = bases.clone();
    if free > 0.0 && total_flex > 0.0 {
        for i in 0..n {
            mains[i] += free * (flexes[i] / total_flex);
        }
    }

    let used: f32 = mains.iter().sum::<f32>() + total_gap;
    let leftover = (content_main - used).max(0.0);

    // Main-axis offset + inter-child spacing per justify rule.
    let (mut cursor, spacing) = match st.main_align {
        Align::Start | Align::Stretch => (0.0, st.gap),
        Align::Center => (leftover / 2.0, st.gap),
        Align::End => (leftover, st.gap),
        Align::SpaceBetween => (
            0.0,
            st.gap + if n > 1 { leftover / (n as f32 - 1.0) } else { 0.0 },
        ),
        Align::SpaceAround => {
            let s = if n > 0 { leftover / n as f32 } else { 0.0 };
            (s / 2.0, st.gap + s)
        }
    };

    let mut boxes = Vec::with_capacity(n);
    for i in 0..n {
        let c = &node.children[i];
        let m = mains[i].max(0.0);
        let child_cross = match c.style.size_cross_of(axis) {
            Size::Fixed(v) => v,
            _ => {
                if st.cross_align == Align::Stretch {
                    content_cross
                } else {
                    axis.cross(measure(c))
                }
            }
        };
        let cross_off = match st.cross_align {
            Align::Center => (content_cross - child_cross) / 2.0,
            Align::End => content_cross - child_cross,
            _ => 0.0,
        };
        let rect = axis.rect(
            content_main_start + cursor,
            content_cross_start + cross_off,
            m,
            child_cross,
        );
        boxes.push(compute(c, rect));
        cursor += m + spacing;
    }

    LayoutBox {
        rect: area,
        key: node.key.clone(),
        children: boxes,
    }
}
