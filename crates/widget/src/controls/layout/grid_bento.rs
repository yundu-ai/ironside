//! Multi-column and asymmetric Bento grid layout widgets: [`LazyGrid`], [`BentoItem`], and
//! [`BentoGrid`].

use std::cell::RefCell;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
#[cfg(feature = "extra-templates")]
use ironside_core::style::{Border, BorderStyle, Color};
use ironside_core::style::{GridLayout, GridTrack, LayoutMode, Overflow, Style};

#[cfg(feature = "extra-templates")]
use crate::theme::current_theme_tokens;

/// Responsive multi-column CSS Grid container backed by [`LayoutMode::Grid`].
///
/// Children are placed sequentially into equal-width `1fr` column tracks with configurable column
/// gap, row gap, padding, and optional vertical scrolling.
pub struct LazyGrid {
    columns: usize,
    gap: f32,
    row_gap: f32,
    padding: Insets<f32>,
    children: RefCell<Vec<WidgetNode>>,
    scroll_y: bool,
}

impl LazyGrid {
    /// Creates a new [`LazyGrid`] with `columns` equal tracks and the given child nodes.
    pub fn new(columns: usize, children: Vec<WidgetNode>) -> Self {
        Self {
            columns: columns.max(1),
            gap: 8.0,
            row_gap: 8.0,
            padding: Insets::zero(),
            children: RefCell::new(children),
            scroll_y: false,
        }
    }

    /// Sets the horizontal gap (in logical pixels) between columns.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// Sets the vertical gap (in logical pixels) between rows.
    pub fn row_gap(mut self, row_gap: f32) -> Self {
        self.row_gap = row_gap.max(0.0);
        self
    }

    /// Sets inner container padding around the grid tracks.
    pub fn padding(mut self, padding: Insets<f32>) -> Self {
        self.padding = padding;
        self
    }

    /// Enables or disables vertical scrolling (`Overflow::Scroll`) on the grid container.
    pub fn scroll_y(mut self, scroll_y: bool) -> Self {
        self.scroll_y = scroll_y;
        self
    }

    /// Returns the clamped column count (always `>= 1`).
    pub fn column_count(&self) -> usize {
        self.columns.max(1)
    }
}

impl Component for LazyGrid {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let cols = self.column_count();
        let children: Vec<WidgetNode> = std::mem::take(&mut *self.children.borrow_mut())
            .into_iter()
            .map(|child| {
                if child.style_ref().and_then(|s| s.min_width).is_none() {
                    child.merge_style(Style {
                        min_width: Some(0.0),
                        ..Style::empty()
                    })
                } else {
                    child
                }
            })
            .collect();
        let overflow_y = self.scroll_y.then_some(Overflow::Scroll);

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::Fr(1.0); cols],
                rows: Vec::new(),
                column_gap: self.gap.max(0.0),
                row_gap: self.row_gap.max(0.0),
            })),
            padding: Some(self.padding),
            overflow_y,
            ..Style::default()
        })
    }
}

/// Single tile inside a [`BentoGrid`], supporting column/row spans and optional surface styling.
#[cfg(feature = "extra-templates")]
pub struct BentoItem {
    col_span: usize,
    row_span: usize,
    node: Option<WidgetNode>,
    background_color: Option<Color>,
    corner_radius: Option<f32>,
}

#[cfg(feature = "extra-templates")]
impl BentoItem {
    /// Creates a new [`BentoItem`] spanning `col_span` columns and `row_span` rows.
    pub fn new(col_span: usize, row_span: usize, node: WidgetNode) -> Self {
        Self {
            col_span: col_span.max(1),
            row_span: row_span.max(1),
            node: Some(node),
            background_color: None,
            corner_radius: None,
        }
    }

    /// Overrides the default themed card background color for this tile.
    pub fn background_color(mut self, color: Color) -> Self {
        self.background_color = Some(color);
        self
    }

    /// Overrides the default corner radius (in logical pixels) for this tile.
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = Some(radius.max(0.0));
        self
    }

    /// Returns the clamped column span (`>= 1`).
    pub fn col_span(&self) -> usize {
        self.col_span.max(1)
    }

    /// Returns the clamped row span (`>= 1`).
    pub fn row_span(&self) -> usize {
        self.row_span.max(1)
    }
}

/// Asymmetric Bento grid layout supporting variable column and row spans per tile.
#[cfg(feature = "extra-templates")]
pub struct BentoGrid {
    columns: usize,
    gap: f32,
    row_height: f32,
    items: RefCell<Vec<BentoItem>>,
}

#[cfg(feature = "extra-templates")]
impl BentoGrid {
    /// Creates a new [`BentoGrid`] with `columns` equal tracks and the provided [`BentoItem`]s.
    pub fn new(columns: usize, items: Vec<BentoItem>) -> Self {
        Self {
            columns: columns.max(1),
            gap: 12.0,
            row_height: 120.0,
            items: RefCell::new(items),
        }
    }

    /// Sets both horizontal and vertical track gaps (in logical pixels).
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// Sets the base height (in logical pixels) of a single row span.
    pub fn row_height(mut self, row_height: f32) -> Self {
        self.row_height = row_height.max(1.0);
        self
    }
}

#[cfg(feature = "extra-templates")]
impl Component for BentoGrid {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let cols = self.columns.max(1);
        let gap = self.gap.max(0.0);
        let row_h = self.row_height.max(1.0);
        let items = std::mem::take(&mut *self.items.borrow_mut());

        let tiles = items
            .into_iter()
            .map(|mut item| {
                let col_span = item.col_span().min(cols);
                let row_span = item.row_span();
                let col_span_u16 = u16::try_from(col_span).unwrap_or(1);
                let row_span_u16 = u16::try_from(row_span).unwrap_or(1);
                let min_h = row_h * row_span as f32 + gap * row_span.saturating_sub(1) as f32;
                let bg = item.background_color.unwrap_or(tokens.surface_panel);
                let radius = item.corner_radius.unwrap_or(12.0);
                let child = item.node.take().unwrap_or_else(WidgetNode::empty);

                WidgetNode::container(vec![child]).with_style(Style {
                    grid_column_span: Some(col_span_u16),
                    grid_row_span: Some(row_span_u16),
                    min_height: Some(min_h),
                    background_color: Some(bg),
                    corner_radius: Some(radius),
                    overflow: Some(Overflow::Clip),
                    border: Some(Border {
                        width: 1.0,
                        color: tokens.border_normal,
                        style: BorderStyle::Solid,
                    }),
                    ..Style::default()
                })
            })
            .collect();

        WidgetNode::container(tiles).with_style(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::Fr(1.0); cols],
                rows: Vec::new(),
                column_gap: gap,
                row_gap: gap,
            })),
            ..Style::default()
        })
    }
}
