//! Fixed-height virtualized list that only mounts, lays out, and paints visible rows.

use std::ops::Range;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, ScrollDelta, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Overflow, Position, Style};
use ironside_reactivity::Signal;

/// Data source for [`VirtualList`], supporting thousands of rows with stable per-row keys.
///
/// Row builders can read per-row [`Signal`]s inside [`VirtualListSource::build_row`]; updating a
/// single row's signal rebuilds only that row component without rebuilding the whole list.
pub trait VirtualListSource: 'static {
    /// Total number of logical rows in the data source.
    fn len(&self) -> usize;

    /// Returns `true` when there are no rows.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Stable identity key for row `index`, used by the reconciler to preserve row widgets across
    /// scroll updates and data mutations.
    fn row_key(&self, index: usize) -> String;

    /// Builds the declarative subtree for row `index`.
    fn build_row(&self, index: usize, ctx: &mut BuildContext) -> WidgetNode;
}

/// Computes the half-open index range `[start, end)` of rows that should be mounted for a
/// fixed-height viewport, including `overscan` buffer rows before and after the visible window.
pub fn visible_row_range(
    total_rows: usize,
    row_height: f32,
    viewport_height: f32,
    scroll_y: f32,
    overscan: usize,
) -> Range<usize> {
    if total_rows == 0
        || !row_height.is_finite()
        || row_height <= 0.0
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
    {
        return 0..0;
    }

    let max_scroll = max_scroll_offset(total_rows, row_height, viewport_height);
    let clamped_y = sanitize_scroll(scroll_y, max_scroll);
    let first_visible = (clamped_y / row_height).floor().max(0.0) as usize;
    let end_visible = ((clamped_y + viewport_height) / row_height).ceil().max(0.0) as usize;

    let start = first_visible.saturating_sub(overscan).min(total_rows);
    let end = end_visible.saturating_add(overscan).min(total_rows);
    start..end
}

/// Computes the maximum vertical scroll offset for a fixed-height virtual list.
pub fn max_scroll_offset(total_rows: usize, row_height: f32, viewport_height: f32) -> f32 {
    if total_rows == 0 || !row_height.is_finite() || row_height <= 0.0 {
        return 0.0;
    }
    let total_height = total_rows as f32 * row_height;
    let vp = if viewport_height.is_finite() {
        viewport_height.max(0.0)
    } else {
        0.0
    };
    (total_height - vp).max(0.0)
}

fn sanitize_scroll(scroll_y: f32, max_scroll: f32) -> f32 {
    if scroll_y.is_finite() {
        scroll_y.clamp(0.0, max_scroll)
    } else {
        0.0
    }
}

/// Fixed-height virtualized list component.
pub struct VirtualList<S: VirtualListSource> {
    source: Rc<S>,
    row_height: f32,
    viewport_height: f32,
    width: Option<f32>,
    scroll_y: Signal<f32>,
    overscan: usize,
    style: Option<Style>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
}

impl<S: VirtualListSource> VirtualList<S> {
    pub fn new(
        source: Rc<S>,
        row_height: f32,
        viewport_height: f32,
        scroll_y: Signal<f32>,
    ) -> Self {
        Self {
            source,
            row_height: row_height.max(1.0),
            viewport_height: viewport_height.max(0.0),
            width: None,
            scroll_y,
            overscan: 2,
            style: None,
            semantic_key: None,
            label: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(0.0));
        self
    }

    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

struct VirtualListRow<S: VirtualListSource> {
    source: Rc<S>,
    index: usize,
    row_height: f32,
    top: f32,
    width: Option<f32>,
}

impl<S: VirtualListSource> Component for VirtualListRow<S> {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let row_content = self.source.build_row(self.index, ctx);
        let row_style = Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(self.top), Some(0.0), None, Some(0.0))),
            width: self.width,
            height: Some(self.row_height),
            ..Style::default()
        };
        WidgetNode::container(vec![row_content]).with_style(row_style)
    }
}

impl<S: VirtualListSource> Component for VirtualList<S> {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let total = self.source.len();
        let row_height = self.row_height;
        let viewport_height = self.viewport_height;
        let max_scroll = max_scroll_offset(total, row_height, viewport_height);
        let scroll_y_signal = self.scroll_y.clone();
        ctx.on_event(move |event| {
            let Event::Wheel(wheel) = event else {
                return EventPropagation::Continue;
            };
            let dy = match wheel.delta {
                ScrollDelta::Lines(_, y) => y * row_height,
                ScrollDelta::Pixels(_, y) => y,
            };
            if !dy.is_finite() || dy.abs() <= f32::EPSILON {
                return EventPropagation::Continue;
            }
            let prev = sanitize_scroll(scroll_y_signal.get(), max_scroll);
            let next = (prev + dy).clamp(0.0, max_scroll);
            if (next - prev).abs() > 1e-4 {
                scroll_y_signal.set(next);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let scroll_y = sanitize_scroll(self.scroll_y.get(), max_scroll);
        let range = visible_row_range(total, row_height, viewport_height, scroll_y, self.overscan);

        let mut children = Vec::with_capacity(range.len());
        for index in range {
            let key = self.source.row_key(index);
            let top = index as f32 * row_height - scroll_y;
            let row = VirtualListRow {
                source: Rc::clone(&self.source),
                index,
                row_height,
                top,
                width: self.width,
            };
            children.push(WidgetNode::keyed_component(key, row));
        }

        let mut container_style = self.style.clone().unwrap_or_default();
        if let Some(w) = self.width {
            container_style.width = Some(w);
        }
        container_style.height = Some(viewport_height);
        container_style.overflow = Some(Overflow::Clip);

        let mut node = WidgetNode::container(children).with_style(container_style);
        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::List);
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}
