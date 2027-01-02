//! Zero-boilerplate layout containers and component embedding helpers.

use ironside_core::component::{Component, WidgetNode};
use ironside_core::style::{GridLayout, GridTrack, Style};

use super::Interactive;

/// Converts a [`WidgetNode`], [`Interactive`], or `Option<WidgetNode>` directly into a
/// [`WidgetNode`] so layout helpers like [`row`], [`col`], [`stack`], and [`grid`] accept inline
/// nodes, interactive builders, and conditional children seamlessly.
///
/// For arbitrary [`Component`] values, pair with [`comp`] or [`keyed_comp`].
pub trait IntoWidgetNode {
    fn into_widget_node(self) -> WidgetNode;
}

impl IntoWidgetNode for WidgetNode {
    fn into_widget_node(self) -> WidgetNode {
        self
    }
}

impl IntoWidgetNode for Interactive {
    fn into_widget_node(self) -> WidgetNode {
        self.into_node()
    }
}

impl IntoWidgetNode for Option<WidgetNode> {
    fn into_widget_node(self) -> WidgetNode {
        self.unwrap_or_else(WidgetNode::empty)
    }
}

fn collect_children<I: IntoWidgetNode>(children: impl IntoIterator<Item = I>) -> Vec<WidgetNode> {
    children
        .into_iter()
        .map(IntoWidgetNode::into_widget_node)
        .collect()
}

/// Embeds any [`Component`] as a [`WidgetNode`] without repeating `WidgetNode::component(...)`.
pub fn comp<C: Component>(component: C) -> WidgetNode {
    WidgetNode::component(component)
}

/// Embeds any [`Component`] with a stable reconciliation key.
pub fn keyed_comp<C: Component>(key: impl Into<String>, component: C) -> WidgetNode {
    WidgetNode::keyed_component(key, component)
}

/// Builds a generic container [`WidgetNode`] from any iterator of [`IntoWidgetNode`] items.
pub fn container<I: IntoWidgetNode>(children: impl IntoIterator<Item = I>) -> WidgetNode {
    WidgetNode::container(collect_children(children))
}

/// Builds an empty styled box container (useful for dividers, progress bars, dots, and color chips).
pub fn block() -> WidgetNode {
    WidgetNode::container(Vec::new())
}

/// Builds an empty [`WidgetNode::Empty`] placeholder.
pub fn empty() -> WidgetNode {
    WidgetNode::empty()
}

/// Builds a horizontal flex container (`FlexDirection::Row`).
pub fn row<I: IntoWidgetNode>(children: impl IntoIterator<Item = I>) -> WidgetNode {
    WidgetNode::container(collect_children(children)).with_style(Style::empty().flex_row())
}

/// Builds a vertical flex container (`FlexDirection::Column`).
pub fn col<I: IntoWidgetNode>(children: impl IntoIterator<Item = I>) -> WidgetNode {
    WidgetNode::container(collect_children(children)).with_style(Style::empty().flex_col())
}

/// Builds a layered stack container (`LayoutMode::Stack`).
pub fn stack<I: IntoWidgetNode>(children: impl IntoIterator<Item = I>) -> WidgetNode {
    WidgetNode::container(collect_children(children)).with_style(Style::empty().stack())
}

/// Builds a CSS Grid container with explicit column [`GridTrack`] definitions.
pub fn grid<I: IntoWidgetNode>(
    columns: impl IntoIterator<Item = GridTrack>,
    children: impl IntoIterator<Item = I>,
) -> WidgetNode {
    let layout = GridLayout::columns(columns.into_iter().collect());
    WidgetNode::container(collect_children(children)).with_style(Style::empty().grid(layout))
}

/// Builds a CSS Grid container with `cols` equal-width `1fr` columns.
pub fn grid_cols<I: IntoWidgetNode>(
    cols: usize,
    children: impl IntoIterator<Item = I>,
) -> WidgetNode {
    grid(std::iter::repeat_n(GridTrack::Fr(1.0), cols), children)
}

/// Builds a flexible spacer that expands to fill remaining space (`flex_grow: 1.0`).
pub fn spacer() -> WidgetNode {
    WidgetNode::container(Vec::new()).with_style(Style::empty().flex_grow(1.0))
}

/// Builds a fixed-size spacer (`width = size`, `height = size`).
pub fn spacer_px(size: f32) -> WidgetNode {
    WidgetNode::container(Vec::new()).with_style(Style::empty().size(size, size))
}
