//! Lay out a representative Nyx desktop shell with the layout engine and print
//! the computed boxes — proving the engine drives a real OS layout, not a toy.
//!
//!   cargo run -p nyx-ui --example shell_layout

use nyx_ui::{Align, Node, Rect, Size, Style};

fn fill_w(h: f32, key: &str) -> Node {
    Node::leaf(0.0, 0.0)
        .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(h)))
        .key(key)
}

fn main() {
    // Top menu bar: full width, fixed height.
    let menubar = fill_w(30.0, "menubar");

    // Body: a fixed sidebar + a flexible content area, filling the middle.
    let body = Node::new(
        Style::row().cross_align(Align::Stretch),
        vec![
            Node::leaf(0.0, 0.0)
                .styled(Style::default().width(Size::Fixed(240.0)))
                .key("sidebar"),
            Node::leaf(0.0, 0.0)
                .styled(Style::default().width(Size::Flex(1.0)))
                .key("content"),
        ],
    )
    .styled(
        Style::row()
            .cross_align(Align::Stretch)
            .width(Size::Flex(1.0))
            .height(Size::Flex(1.0)),
    )
    .key("body");

    // Dock band: a centered pill near the bottom.
    let dock_band = Node::new(
        Style::row().main_align(Align::Center).cross_align(Align::Center),
        vec![Node::leaf(0.0, 0.0)
            .styled(Style::default().width(Size::Fixed(520.0)).height(Size::Fixed(64.0)))
            .key("dock")],
    )
    .styled(
        Style::row()
            .main_align(Align::Center)
            .cross_align(Align::Center)
            .width(Size::Flex(1.0))
            .height(Size::Fixed(96.0)),
    )
    .key("dock_band");

    let screen = Node::new(
        Style::column().cross_align(Align::Stretch),
        vec![menubar, body, dock_band],
    )
    .key("screen");

    let layout = screen.layout(Rect::new(0.0, 0.0, 1440.0, 900.0));

    println!("Nyx shell layout @ 1440x900:\n");
    println!("  {:<10} {:>7} {:>7} {:>7} {:>7}", "node", "x", "y", "w", "h");
    println!("  {}", "-".repeat(44));
    layout.walk(&mut |b| {
        if let Some(k) = &b.key {
            println!(
                "  {:<10} {:>7.0} {:>7.0} {:>7.0} {:>7.0}",
                k, b.rect.x, b.rect.y, b.rect.w, b.rect.h
            );
        }
    });
}
