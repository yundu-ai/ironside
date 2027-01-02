//! Full-viewport snap paging feed ([`PagingFeed`]) in vertical or horizontal orientation.

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Transform};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

/// Scroll and snap orientation for [`PagingFeed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PagingAxis {
    #[default]
    Vertical,
    Horizontal,
}

/// Computes the target page index after a drag of `delta_px` along the active paging axis.
///
/// Negative `delta_px` (dragging up or left) advances to the next page once `|delta_px|` exceeds
/// `page_size * threshold`; positive `delta_px` retreats to the previous page.
pub fn next_page_after_drag(
    current: usize,
    count: usize,
    delta_px: f32,
    page_size: f32,
    threshold: f32,
) -> usize {
    if count == 0 {
        return 0;
    }
    let last = count - 1;
    let clamped_current = current.min(last);
    if page_size <= 0.0 {
        return clamped_current;
    }
    let ratio = threshold.clamp(0.05, 0.95);
    let min_delta = page_size * ratio;
    if delta_px <= -min_delta {
        (clamped_current + 1).min(last)
    } else if delta_px >= min_delta {
        clamped_current.saturating_sub(1)
    } else {
        clamped_current
    }
}

/// Full-viewport snap paging feed (Reels/TikTok style) with pointer capture and keyboard paging.
pub struct PagingFeed {
    pages: RefCell<Vec<WidgetNode>>,
    page_count: usize,
    current_page: Signal<usize>,
    axis: PagingAxis,
    page_width: f32,
    page_height: f32,
    snap_threshold: f32,
    on_page_change: Option<Rc<dyn Fn(usize)>>,
    semantic_key: Option<SemanticKey>,
    drag_start_pos: Signal<Option<f32>>,
    drag_offset: Signal<f32>,
}

impl PagingFeed {
    /// Creates a new [`PagingFeed`] backed by `pages` and synchronized with `current_page`.
    pub fn new(pages: Vec<WidgetNode>, current_page: Signal<usize>) -> Self {
        let count = pages.len();
        Self {
            pages: RefCell::new(pages),
            page_count: count,
            current_page,
            axis: PagingAxis::Vertical,
            page_width: 390.0,
            page_height: 640.0,
            snap_threshold: 0.25,
            on_page_change: None,
            semantic_key: None,
            drag_start_pos: Signal::new(None),
            drag_offset: Signal::new(0.0),
        }
    }

    /// Sets the paging axis (`Vertical` or `Horizontal`).
    pub fn axis(mut self, axis: PagingAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Sets the viewport width and height of each page in logical pixels.
    pub fn page_size(mut self, width: f32, height: f32) -> Self {
        self.page_width = width.max(40.0);
        self.page_height = height.max(40.0);
        self
    }

    /// Sets the fractional drag threshold (`0.05..=0.95`) required to snap to an adjacent page.
    pub fn snap_threshold(mut self, threshold: f32) -> Self {
        self.snap_threshold = threshold.clamp(0.05, 0.95);
        self
    }

    /// Registers a callback invoked when the active page index changes.
    pub fn on_page_change(mut self, callback: impl Fn(usize) + 'static) -> Self {
        self.on_page_change = Some(Rc::new(callback));
        self
    }

    /// Assigns an optional [`SemanticKey`] to the paging feed region.
    pub fn with_semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct PageIndicator {
    page_count: usize,
    current_page: Signal<usize>,
    axis: PagingAxis,
}

impl Component for PageIndicator {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let active = self.current_page.get();
        let dots: Vec<WidgetNode> = (0..self.page_count)
            .map(|idx| {
                let is_active = idx == active;
                let (w, h) = match (self.axis, is_active) {
                    (PagingAxis::Vertical, true) => (6.0, 18.0),
                    (PagingAxis::Vertical, false) => (6.0, 6.0),
                    (PagingAxis::Horizontal, true) => (18.0, 6.0),
                    (PagingAxis::Horizontal, false) => (6.0, 6.0),
                };
                WidgetNode::container(Vec::new()).with_style(Style {
                    width: Some(w),
                    height: Some(h),
                    corner_radius: Some(3.0),
                    background_color: Some(if is_active {
                        tokens.accent_primary
                    } else {
                        tokens.border_normal
                    }),
                    ..Style::default()
                })
            })
            .collect();

        let dir = match self.axis {
            PagingAxis::Vertical => FlexDirection::Column,
            PagingAxis::Horizontal => FlexDirection::Row,
        };
        WidgetNode::container(dots).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: dir,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Center,
                gap: 6.0,
            })),
            padding: Some(Insets::all(6.0)),
            ..Style::default()
        })
    }
}

impl Component for PagingFeed {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let axis = self.axis;
        let page_count = self.page_count;
        let page_span = match axis {
            PagingAxis::Vertical => self.page_height,
            PagingAxis::Horizontal => self.page_width,
        };
        let threshold = self.snap_threshold;
        let current_sig = self.current_page;
        let start_sig = self.drag_start_pos;
        let offset_sig = self.drag_offset;
        let on_page_change = self.on_page_change.clone();

        ctx.on_event(move |event| match event {
            Event::Pointer(p) => {
                let coord = match axis {
                    PagingAxis::Vertical => p.position.1,
                    PagingAxis::Horizontal => p.position.0,
                };
                match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        request_pointer_capture(p.pointer_id, p.widget_id);
                        start_sig.set(Some(coord));
                        offset_sig.set(0.0);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Move => {
                        let Some(start) = start_sig.get_untracked() else {
                            return EventPropagation::Continue;
                        };
                        offset_sig.set(coord - start);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel => {
                        if start_sig.get_untracked().is_none() {
                            return EventPropagation::Continue;
                        }
                        release_pointer_capture(p.pointer_id);
                        let delta = offset_sig.get_untracked();
                        start_sig.set(None);
                        offset_sig.set(0.0);
                        let prev = current_sig.get_untracked();
                        let next =
                            next_page_after_drag(prev, page_count, delta, page_span, threshold);
                        if next != prev {
                            current_sig.set(next);
                            if let Some(cb) = &on_page_change {
                                cb(next);
                            }
                        }
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                }
            }
            Event::Keyboard(k) => {
                let prev = current_sig.get_untracked();
                let last = page_count.saturating_sub(1);
                let next = match (axis, &k.key) {
                    (PagingAxis::Vertical, Key::ArrowDown)
                    | (PagingAxis::Horizontal, Key::ArrowRight) => (prev + 1).min(last),
                    (PagingAxis::Vertical, Key::ArrowUp)
                    | (PagingAxis::Horizontal, Key::ArrowLeft) => prev.saturating_sub(1),
                    _ => return EventPropagation::Continue,
                };
                if next != prev {
                    current_sig.set(next);
                    if let Some(cb) = &on_page_change {
                        cb(next);
                    }
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let active_idx = self
            .current_page
            .get_untracked()
            .min(self.page_count.saturating_sub(1));
        let drag_dx = self.drag_offset.get_untracked();
        let translate = -(active_idx as f32) * page_span + drag_dx;
        let transform = match self.axis {
            PagingAxis::Vertical => Transform::translate(0.0, translate),
            PagingAxis::Horizontal => Transform::translate(translate, 0.0),
        };

        let raw_pages = std::mem::take(&mut *self.pages.borrow_mut());
        let page_nodes: Vec<WidgetNode> = raw_pages
            .into_iter()
            .map(|page| {
                WidgetNode::container(vec![page]).with_style(Style {
                    width: Some(self.page_width),
                    height: Some(self.page_height),
                    flex_shrink: Some(0.0),
                    transform: Some(transform),
                    overflow: Some(Overflow::Clip),
                    background_color: Some(tokens.surface_canvas),
                    ..Style::default()
                })
            })
            .collect();

        let track_dir = match self.axis {
            PagingAxis::Vertical => FlexDirection::Column,
            PagingAxis::Horizontal => FlexDirection::Row,
        };
        let viewport = WidgetNode::container(page_nodes).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: track_dir,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Start,
                gap: 0.0,
            })),
            width: Some(self.page_width),
            height: Some(self.page_height),
            overflow: Some(Overflow::Clip),
            corner_radius: Some(12.0),
            ..Style::default()
        });

        let indicator = WidgetNode::component(PageIndicator {
            page_count: self.page_count,
            current_page: self.current_page,
            axis: self.axis,
        });

        let outer_dir = match self.axis {
            PagingAxis::Vertical => FlexDirection::Row,
            PagingAxis::Horizontal => FlexDirection::Column,
        };
        let mut node = WidgetNode::container(vec![viewport, indicator]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: outer_dir,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Region));
        }
        node
    }
}
