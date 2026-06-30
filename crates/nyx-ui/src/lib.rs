//! # nyx-ui
//!
//! A small, dependency-free **flexbox-style layout engine** over a [`Node`]
//! tree. It turns a declarative UI description plus an available [`Rect`] into
//! a tree of absolute boxes — the data-driven foundation the interactive shell
//! and the renderer build their scenes from, instead of hand-placed pixels.
//!
//! ```
//! use nyx_ui::{Node, Style, Size, Rect, Align};
//!
//! // A classic sidebar + content split.
//! let ui = Node::new(
//!     Style::row().gap(8.0).cross_align(Align::Stretch),
//!     vec![
//!         Node::leaf(120.0, 0.0)
//!             .styled(Style::default().width(Size::Fixed(120.0)))
//!             .key("sidebar"),
//!         Node::leaf(0.0, 0.0)
//!             .styled(Style::default().width(Size::Flex(1.0)))
//!             .key("content"),
//!     ],
//! );
//!
//! let root = ui.layout(Rect::new(0.0, 0.0, 400.0, 300.0));
//! let content = root.find("content").unwrap().rect;
//! assert_eq!(content.w, 272.0); // 400 - 120 (sidebar) - 8 (gap)
//! assert_eq!(content.h, 300.0); // stretched to fill the cross axis
//! assert_eq!(content.x, 128.0); // after the sidebar + gap
//! ```

mod geometry;
mod layout;
mod style;

pub use geometry::{Axis, Edges, Rect};
pub use layout::{measure, LayoutBox};
pub use style::{Align, Node, Size, Style};

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 0.01, "{what}: {a} != {b}");
    }

    fn fixed_w(w: f32, h: f32) -> Node {
        Node::leaf(w, h).styled(Style::default().width(Size::Fixed(w)).height(Size::Fixed(h)))
    }

    #[test]
    fn row_with_fixed_children_and_gap() {
        let ui = Node::new(
            Style::row().gap(10.0),
            vec![fixed_w(20.0, 24.0), fixed_w(30.0, 24.0), fixed_w(40.0, 24.0)],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 200.0, 50.0));
        let xs: Vec<f32> = root.children.iter().map(|c| c.rect.x).collect();
        approx(xs[0], 0.0, "x0");
        approx(xs[1], 30.0, "x1"); // 20 + gap
        approx(xs[2], 70.0, "x2"); // 20 + 10 + 30 + 10
        approx(root.children[2].rect.w, 40.0, "w2");
    }

    #[test]
    fn flex_child_fills_remaining_space() {
        let content = Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0)));
        let ui = Node::new(
            Style::row().cross_align(Align::Stretch),
            vec![fixed_w(20.0, 40.0), content],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 40.0));
        approx(root.children[1].rect.x, 20.0, "flex x");
        approx(root.children[1].rect.w, 80.0, "flex w");
        approx(root.children[1].rect.h, 40.0, "stretched h");
    }

    #[test]
    fn two_flex_children_split_evenly() {
        let flex = || Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0)));
        let ui = Node::new(Style::row(), vec![flex(), flex()]);
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 10.0));
        approx(root.children[0].rect.w, 50.0, "a");
        approx(root.children[1].rect.w, 50.0, "b");
        approx(root.children[1].rect.x, 50.0, "b x");
    }

    #[test]
    fn weighted_flex_distribution() {
        let mk = |g: f32| Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(g)));
        let ui = Node::new(Style::row(), vec![mk(1.0), mk(3.0)]);
        let root = ui.layout(Rect::new(0.0, 0.0, 120.0, 10.0));
        approx(root.children[0].rect.w, 30.0, "1x");
        approx(root.children[1].rect.w, 90.0, "3x");
    }

    #[test]
    fn column_stacks_vertically() {
        let ui = Node::new(Style::column(), vec![fixed_w(10.0, 30.0), fixed_w(10.0, 40.0)]);
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 100.0));
        approx(root.children[0].rect.y, 0.0, "y0");
        approx(root.children[0].rect.h, 30.0, "h0");
        approx(root.children[1].rect.y, 30.0, "y1");
        approx(root.children[1].rect.h, 40.0, "h1");
    }

    #[test]
    fn center_and_space_between() {
        // Center a single fixed child.
        let centered = Node::new(Style::row().main_align(Align::Center), vec![fixed_w(20.0, 10.0)])
            .layout(Rect::new(0.0, 0.0, 100.0, 10.0));
        approx(centered.children[0].rect.x, 40.0, "centered x");

        // Space-between pushes two children to the ends.
        let between = Node::new(
            Style::row().main_align(Align::SpaceBetween),
            vec![fixed_w(20.0, 10.0), fixed_w(20.0, 10.0)],
        )
        .layout(Rect::new(0.0, 0.0, 100.0, 10.0));
        approx(between.children[0].rect.x, 0.0, "sb left");
        approx(between.children[1].rect.x, 80.0, "sb right");
    }

    #[test]
    fn padding_insets_content() {
        let child = Node::leaf(0.0, 0.0)
            .styled(Style::default().width(Size::Flex(1.0)).height(Size::Flex(1.0)));
        let ui = Node::new(
            Style::row().padding(Edges::all(10.0)).cross_align(Align::Stretch),
            vec![child],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 100.0));
        let r = root.children[0].rect;
        approx(r.x, 10.0, "x");
        approx(r.y, 10.0, "y");
        approx(r.w, 80.0, "w");
        approx(r.h, 80.0, "h");
    }

    #[test]
    fn cross_center_positions_child() {
        let ui = Node::new(
            Style::row().cross_align(Align::Center),
            vec![fixed_w(20.0, 40.0)],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 100.0));
        approx(root.children[0].rect.y, 30.0, "cross center y"); // (100-40)/2
    }

    #[test]
    fn nested_layout_accumulates_offsets() {
        // A column whose second row contains the keyed target.
        let inner = Node::new(
            Style::row().padding(Edges::all(5.0)),
            vec![fixed_w(10.0, 10.0).key("target")],
        )
        .styled(Style::row().padding(Edges::all(5.0)).height(Size::Fixed(30.0)));
        let ui = Node::new(
            Style::column().gap(8.0),
            vec![fixed_w(10.0, 20.0), inner],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 100.0));
        let target = root.find("target").unwrap();
        // inner row starts at y = 20 + gap 8 = 28, plus its padding 5 → 33.
        approx(target.rect.y, 33.0, "nested y");
        approx(target.rect.x, 5.0, "nested x"); // inner padding-left
    }

    #[test]
    fn find_and_count() {
        let ui = Node::new(
            Style::row(),
            vec![fixed_w(10.0, 10.0).key("a"), fixed_w(10.0, 10.0).key("b")],
        );
        let root = ui.layout(Rect::new(0.0, 0.0, 100.0, 10.0));
        assert!(root.find("a").is_some());
        assert!(root.find("missing").is_none());
        assert_eq!(root.count(), 3); // root + 2 children
    }

    #[test]
    fn measure_reports_natural_size() {
        let ui = Node::new(
            Style::row().gap(4.0).padding(Edges::all(6.0)),
            vec![fixed_w(20.0, 30.0), fixed_w(10.0, 40.0)],
        );
        let (w, h) = measure(&ui);
        approx(w, 20.0 + 4.0 + 10.0 + 12.0, "natural w"); // children + gap + padding
        approx(h, 40.0 + 12.0, "natural h"); // tallest child + padding
    }
}
