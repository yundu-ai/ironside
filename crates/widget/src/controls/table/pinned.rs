//! Pinned-column dual-axis virtualized table planner & renderer (`ColumnPin`,
//! `PinnedVirtualTable`, ADR-0039 §2).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    ScrollDelta, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, Overflow, Position, Style};
use ironside_reactivity::Signal;

use crate::controls::data::{SelectionModel, max_scroll_offset, visible_row_range};
use crate::ergonomics::{StyledNode, col, row, text};
use crate::theme::current_theme_tokens;

/// Horizontal pinning side for a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnPin {
    #[default]
    None,
    Left,
    Right,
}

/// Column definition supporting left/right pinning and explicit logical width.
#[derive(Debug, Clone, PartialEq)]
pub struct PinnedColumnDef {
    pub id: String,
    pub title: String,
    pub width: f32,
    pub pin: ColumnPin,
}

impl PinnedColumnDef {
    pub fn new(id: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: width.max(32.0),
            pin: ColumnPin::None,
        }
    }

    pub const fn pin(mut self, pin: ColumnPin) -> Self {
        self.pin = pin;
        self
    }
}

/// Dual-axis virtualization window computed for one frame of a pinned-column table.
#[derive(Debug, Clone, PartialEq)]
pub struct DualAxisTableWindow {
    pub left_pinned: Vec<usize>,
    pub visible_center: Vec<usize>,
    pub right_pinned: Vec<usize>,
    pub left_spacer_px: f32,
    pub right_spacer_px: f32,
    pub visible_rows: std::ops::Range<usize>,
    pub top_spacer_px: f32,
    pub bottom_spacer_px: f32,
}

fn sanitize_scroll(offset: f32, max_offset: f32) -> f32 {
    if offset.is_finite() {
        offset.clamp(0.0, max_offset.max(0.0))
    } else {
        0.0
    }
}

fn apply_scroll_delta(sig: &Signal<f32>, delta: f32, max_offset: f32) -> bool {
    if !delta.is_finite() || delta.abs() <= f32::EPSILON {
        return false;
    }
    let prev = sanitize_scroll(sig.get(), max_offset);
    let next = (prev + delta).clamp(0.0, max_offset);
    if (next - prev).abs() > 1e-4 {
        sig.set(next);
        true
    } else {
        false
    }
}

struct ColumnSpans {
    left_w: f32,
    right_w: f32,
    center_w: f32,
    center_vp: f32,
    max_x: f32,
    col_step: f32,
}

fn measure_column_spans(columns: &[PinnedColumnDef], viewport_width: f32) -> ColumnSpans {
    let (mut left_w, mut right_w, mut center_w, mut first_c) = (0.0f32, 0.0f32, 0.0f32, None);
    for col in columns {
        match col.pin {
            ColumnPin::Left => left_w += col.width,
            ColumnPin::Right => right_w += col.width,
            ColumnPin::None => {
                first_c.get_or_insert(col.width);
                center_w += col.width;
            }
        }
    }
    let center_vp = (viewport_width - left_w - right_w).max(1.0);
    ColumnSpans {
        left_w,
        right_w,
        center_w,
        center_vp,
        max_x: (center_w - center_vp).max(0.0),
        col_step: first_c.map_or(60.0, |w| w.clamp(32.0, 120.0)),
    }
}

/// Computes which columns (left-pinned, horizontally virtualized center slice, right-pinned) and
/// which vertical rows are mounted inside a viewport without building offscreen cells.
#[allow(clippy::too_many_arguments)]
pub fn compute_dual_axis_window(
    columns: &[PinnedColumnDef],
    row_count: usize,
    row_height: f32,
    viewport_width: f32,
    viewport_height: f32,
    scroll_x: f32,
    scroll_y: f32,
    overscan_rows: usize,
    overscan_cols: usize,
) -> DualAxisTableWindow {
    let spans = measure_column_spans(columns, viewport_width);
    let (mut left_pinned, mut center, mut right_pinned) = (Vec::new(), Vec::new(), Vec::new());
    let mut acc = 0.0f32;
    for (i, col) in columns.iter().enumerate() {
        match col.pin {
            ColumnPin::Left => left_pinned.push(i),
            ColumnPin::Right => right_pinned.push(i),
            ColumnPin::None => {
                center.push((i, acc, col.width));
                acc += col.width;
            }
        }
    }

    let sx = sanitize_scroll(scroll_x, spans.max_x);
    let sx_end = sx + spans.center_vp;
    let first_vis = center
        .iter()
        .position(|&(_, start, w)| start + w > sx)
        .unwrap_or(center.len());
    let last_vis = center
        .iter()
        .rposition(|&(_, start, _)| start < sx_end)
        .map_or(first_vis, |p| p + 1);

    let start_idx = first_vis.saturating_sub(overscan_cols);
    let end_idx = (last_vis + overscan_cols).min(center.len());
    let visible_center: Vec<usize> = center[start_idx..end_idx]
        .iter()
        .map(|&(i, _, _)| i)
        .collect();
    let left_spacer_px = center.get(start_idx).map_or(0.0, |&(_, x, _)| x);
    let visible_end_x = if end_idx > start_idx {
        center
            .get(end_idx - 1)
            .map_or(left_spacer_px, |&(_, x, w)| x + w)
    } else {
        left_spacer_px
    };
    let right_spacer_px = (spans.center_w - visible_end_x).max(0.0);

    let visible_rows = visible_row_range(
        row_count,
        row_height,
        viewport_height,
        scroll_y,
        overscan_rows,
    );
    let top_spacer_px = (visible_rows.start as f32) * row_height;
    let bottom_spacer_px = (row_count.saturating_sub(visible_rows.end) as f32) * row_height;

    DualAxisTableWindow {
        left_pinned,
        visible_center,
        right_pinned,
        left_spacer_px,
        right_spacer_px,
        visible_rows,
        top_spacer_px,
        bottom_spacer_px,
    }
}

type CellTextFn = Rc<dyn Fn(usize, usize) -> String>;

/// Dual-axis virtualized table component supporting left/right pinned columns and unified
/// [`SelectionModel`] multi-selection.
pub struct PinnedVirtualTable {
    columns: Vec<PinnedColumnDef>,
    row_count: usize,
    row_height: f32,
    viewport_width: f32,
    viewport_height: f32,
    scroll_x: Signal<f32>,
    scroll_y: Signal<f32>,
    selection: Signal<SelectionModel>,
    cell_text: CellTextFn,
}

impl PinnedVirtualTable {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        columns: Vec<PinnedColumnDef>,
        row_count: usize,
        row_height: f32,
        viewport_width: f32,
        viewport_height: f32,
        scroll_x: Signal<f32>,
        scroll_y: Signal<f32>,
        selection: Signal<SelectionModel>,
        cell_text: impl Fn(usize, usize) -> String + 'static,
    ) -> Self {
        Self {
            columns,
            row_count,
            row_height: row_height.max(16.0),
            viewport_width: viewport_width.max(80.0),
            viewport_height: viewport_height.max(40.0),
            scroll_x,
            scroll_y,
            selection,
            cell_text: Rc::new(cell_text),
        }
    }
}

fn fixed_box(width: f32, height: f32) -> Style {
    Style {
        width: Some(width),
        height: Some(height),
        flex_shrink: Some(0.0),
        ..Style::empty()
    }
}

fn spacer_node(width: f32, height: f32) -> WidgetNode {
    WidgetNode::container(Vec::new()).with_style(fixed_box(width, height))
}

struct TableScrollCtx {
    scroll_x: Signal<f32>,
    scroll_y: Signal<f32>,
    selection: Signal<SelectionModel>,
    row_count: usize,
    row_h: f32,
    vp_h: f32,
    max_x: f32,
    max_y: f32,
    col_step: f32,
}

impl TableScrollCtx {
    fn scroll_row_into_view(&self, row_idx: usize) {
        let top = (row_idx as f32) * self.row_h;
        let cur = sanitize_scroll(self.scroll_y.get(), self.max_y);
        let next = if top < cur {
            top
        } else if top + self.row_h > cur + self.vp_h {
            (top + self.row_h - self.vp_h).max(0.0)
        } else {
            return;
        }
        .clamp(0.0, self.max_y);
        if (next - cur).abs() > 1e-4 {
            self.scroll_y.set(next);
        }
    }

    fn handle(&self, event: &Event) -> EventPropagation {
        match event {
            Event::Wheel(w) => {
                let (rx, ry) = match w.delta {
                    ScrollDelta::Lines(x, y) => (x * self.col_step, y * self.row_h),
                    ScrollDelta::Pixels(x, y) => (x, y),
                };
                let shift_h =
                    w.modifiers.shift && rx.abs() <= f32::EPSILON && ry.abs() > f32::EPSILON;
                let (dx, dy) = if shift_h { (ry, 0.0) } else { (rx, ry) };
                let moved = apply_scroll_delta(&self.scroll_x, dx, self.max_x)
                    | apply_scroll_delta(&self.scroll_y, dy, self.max_y);
                if moved {
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            Event::Keyboard(k) => match &k.key {
                Key::ArrowDown | Key::ArrowUp => {
                    let delta = if k.key == Key::ArrowDown { 1 } else { -1 };
                    let mut focused = None;
                    self.selection.update(|m| {
                        focused = m.move_focus(delta, self.row_count, k.modifiers.shift)
                    });
                    if let Some(ri) = focused {
                        self.scroll_row_into_view(ri);
                    }
                    EventPropagation::Stop
                }
                Key::PageDown | Key::PageUp => {
                    let sign = if k.key == Key::PageDown { 1.0 } else { -1.0 };
                    apply_scroll_delta(&self.scroll_y, sign * self.vp_h, self.max_y);
                    EventPropagation::Stop
                }
                Key::ArrowRight | Key::ArrowLeft => {
                    let sign = if k.key == Key::ArrowRight { 1.0 } else { -1.0 };
                    apply_scroll_delta(&self.scroll_x, sign * self.col_step, self.max_x);
                    EventPropagation::Stop
                }
                Key::Character(c) if c.eq_ignore_ascii_case("a") && k.modifiers.primary() => {
                    self.selection.update(|m| m.select_all(self.row_count));
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            _ => EventPropagation::Continue,
        }
    }
}

impl Component for PinnedVirtualTable {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let spans = measure_column_spans(&self.columns, self.viewport_width);
        let table_w = spans.left_w + spans.center_vp + spans.right_w;
        let max_y = max_scroll_offset(self.row_count, self.row_height, self.viewport_height);
        let scroll_ctx = TableScrollCtx {
            scroll_x: self.scroll_x,
            scroll_y: self.scroll_y,
            selection: self.selection,
            row_count: self.row_count,
            row_h: self.row_height,
            vp_h: self.viewport_height,
            max_x: spans.max_x,
            max_y,
            col_step: spans.col_step,
        };
        ctx.on_event(move |ev| scroll_ctx.handle(ev));

        let tokens = current_theme_tokens();
        let sx = sanitize_scroll(self.scroll_x.get(), spans.max_x);
        let sy = sanitize_scroll(self.scroll_y.get(), max_y);
        let sel = self.selection.get();
        let win = compute_dual_axis_window(
            &self.columns,
            self.row_count,
            self.row_height,
            self.viewport_width,
            self.viewport_height,
            sx,
            sy,
            2,
            1,
        );

        let build_cell = |ci: usize, row_idx: Option<usize>, is_sel: bool| {
            let cdef = &self.columns[ci];
            let label = row_idx.map_or_else(|| cdef.title.clone(), |ri| (self.cell_text)(ri, ci));
            let fg = if is_sel {
                tokens.text_on_accent
            } else {
                tokens.text_primary
            };
            WidgetNode::container(vec![text(label).text_color(fg).font_size(13.0)])
                .px(8.0)
                .style_with(Style {
                    overflow: Some(Overflow::Clip),
                    ..fixed_box(cdef.width, self.row_height)
                })
        };
        let build_band = |cols: &[usize], w: f32, ri: Option<usize>, is_sel: bool| {
            let cells: Vec<_> = cols.iter().map(|&ci| build_cell(ci, ri, is_sel)).collect();
            row(cells).style_with(fixed_box(w, self.row_height))
        };
        let build_center = |ri: Option<usize>, is_sel: bool, bg: Option<Color>| {
            let mut items = Vec::with_capacity(win.visible_center.len() + 2);
            if win.left_spacer_px > 0.0 {
                items.push(spacer_node(win.left_spacer_px, self.row_height));
            }
            items.extend(
                win.visible_center
                    .iter()
                    .map(|&ci| build_cell(ci, ri, is_sel)),
            );
            if win.right_spacer_px > 0.0 {
                items.push(spacer_node(win.right_spacer_px, self.row_height));
            }
            let track = row(items).style_with(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(Some(0.0), None, None, Some(-sx))),
                width: Some(spans.center_w.max(spans.center_vp)),
                height: Some(self.row_height),
                ..Style::empty()
            });
            WidgetNode::container(vec![track]).with_style(Style {
                overflow: Some(Overflow::Clip),
                background_color: bg,
                ..fixed_box(spans.center_vp, self.row_height)
            })
        };

        let header = row([
            build_band(&win.left_pinned, spans.left_w, None, false).bg(tokens.surface_panel),
            build_center(None, false, Some(tokens.surface_control)),
            build_band(&win.right_pinned, spans.right_w, None, false).bg(tokens.surface_panel),
        ])
        .style_with(fixed_box(table_w, self.row_height))
        .border(1.0, tokens.border_normal);

        let mut body = Vec::with_capacity(win.visible_rows.len() + 2);
        if win.top_spacer_px > 0.0 {
            body.push(spacer_node(table_w, win.top_spacer_px));
        }
        for ri in win.visible_rows {
            let is_sel = sel.is_selected(ri);
            let bg = if is_sel {
                tokens.accent_primary
            } else if ri % 2 == 0 {
                tokens.surface_canvas
            } else {
                tokens.surface_panel
            };
            let sel_sig = self.selection;
            let row_node = row([
                build_band(&win.left_pinned, spans.left_w, Some(ri), is_sel),
                build_center(Some(ri), is_sel, None),
                build_band(&win.right_pinned, spans.right_w, Some(ri), is_sel),
            ])
            .style_with(fixed_box(table_w, self.row_height))
            .bg(bg)
            .on_event(move |ev| {
                let Event::Pointer(p) = ev else {
                    return EventPropagation::Continue;
                };
                if p.kind != PointerEventKind::Down || p.button != PointerButton::Left {
                    return EventPropagation::Continue;
                }
                sel_sig.update(|m| {
                    match (p.modifiers.shift, p.modifiers.ctrl || p.modifiers.meta) {
                        (true, _) => m.extend_range(ri),
                        (false, true) => m.toggle_disjoint(ri),
                        (false, false) => m.select_single(ri),
                    }
                });
                EventPropagation::Stop
            })
            .semantics(
                WidgetSemantics::new(
                    SemanticKey::new(format!("table/row/{ri}")).unwrap(),
                    SemanticRole::Row,
                )
                .with_label(format!("Row {ri}")),
            );
            body.push(row_node);
        }
        if win.bottom_spacer_px > 0.0 {
            body.push(spacer_node(table_w, win.bottom_spacer_px));
        }

        let body_h = ((self.row_count as f32) * self.row_height).max(self.viewport_height);
        let body_track = col(body).style_with(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(-sy), Some(0.0), None, Some(0.0))),
            width: Some(table_w),
            height: Some(body_h),
            ..Style::empty()
        });
        let body_viewport = WidgetNode::container(vec![body_track]).with_style(Style {
            width: Some(table_w),
            height: Some(self.viewport_height),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        });

        col([header, body_viewport])
            .w(table_w)
            .border(1.0, tokens.border_normal)
    }
}
