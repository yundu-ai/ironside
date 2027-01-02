//! Interactive draggable split container & resize sash for [`super::DockWorkspace`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::tree::{DockLayoutState, DockSplitAxis};

pub(super) const SPLIT_HANDLE_THICKNESS: f32 = 6.0;
pub(super) const MIN_DRAG_RATIO: f32 = 0.15;
pub(super) const MAX_DRAG_RATIO: f32 = 0.85;
const DEFAULT_DRAG_SPAN_PX: f32 = 600.0;
const KEYBOARD_RESIZE_STEP: f32 = 0.05;

pub(super) type SplitResizeCallback = Rc<dyn Fn(&str, f32)>;
type HandlePressSlot = Rc<Cell<Option<Option<(f32, f32)>>>>;

#[derive(Debug, Clone, Copy)]
struct SplitDragSession {
    pointer_id: u64,
    start_pos: f32,
    initial_ratio: f32,
    usable_span: f32,
}

fn axis_coord(axis: DockSplitAxis, point: (f32, f32)) -> f32 {
    match axis {
        DockSplitAxis::Horizontal => point.0,
        DockSplitAxis::Vertical => point.1,
    }
}

fn apply_split_ratio(
    state: &Signal<DockLayoutState>,
    on_resize: &Option<SplitResizeCallback>,
    split_id: &str,
    ratio: f32,
) {
    let clamped = ratio.clamp(MIN_DRAG_RATIO, MAX_DRAG_RATIO);
    let mut changed = false;
    state.update(|s| {
        changed = s.resize_split(split_id, clamped);
    });
    if changed && let Some(cb) = on_resize {
        cb(split_id, clamped);
    }
}

struct DockSplitHandle {
    split_id: String,
    axis: DockSplitAxis,
    ratio: f32,
    state: Signal<DockLayoutState>,
    on_resize: Option<SplitResizeCallback>,
    handle_press: HandlePressSlot,
}

impl Component for DockSplitHandle {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let press = Rc::clone(&self.handle_press);
        let axis = self.axis;
        let ratio = self.ratio;
        let split_id = self.split_id.clone();
        let state = self.state;
        let on_resize = self.on_resize.clone();

        ctx.on_event(move |event| match event {
            Event::Pointer(p)
                if p.kind == PointerEventKind::Down && p.button == PointerButton::Left =>
            {
                press.set(Some(p.local_position));
                // Let the pointer-down bubble immediately to `DockSplitContainer` so it can infer
                // exact usable container span from both local positions and capture the pointer.
                EventPropagation::Continue
            }
            Event::Keyboard(k) => {
                let delta = match (axis, &k.key) {
                    (DockSplitAxis::Horizontal, Key::ArrowRight)
                    | (DockSplitAxis::Vertical, Key::ArrowDown) => KEYBOARD_RESIZE_STEP,
                    (DockSplitAxis::Horizontal, Key::ArrowLeft)
                    | (DockSplitAxis::Vertical, Key::ArrowUp) => -KEYBOARD_RESIZE_STEP,
                    _ => return EventPropagation::Continue,
                };
                apply_split_ratio(&state, &on_resize, &split_id, ratio + delta);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let hover_style = Style::empty().bg(tokens.accent_primary);
        let base_style = match self.axis {
            DockSplitAxis::Horizontal => Style {
                width: Some(SPLIT_HANDLE_THICKNESS),
                min_width: Some(SPLIT_HANDLE_THICKNESS),
                flex_shrink: Some(0.0),
                background_color: Some(tokens.border_normal),
                cursor: Some(CursorShape::ColResize),
                ..Style::default()
            },
            DockSplitAxis::Vertical => Style {
                height: Some(SPLIT_HANDLE_THICKNESS),
                min_height: Some(SPLIT_HANDLE_THICKNESS),
                flex_shrink: Some(0.0),
                background_color: Some(tokens.border_normal),
                cursor: Some(CursorShape::RowResize),
                ..Style::default()
            },
        }
        .on_hover(hover_style);

        let sem_key = SemanticKey::new(format!("dock/split/{}/handle", self.split_id))
            .unwrap_or_else(|_| SemanticKey::new("dock/split/handle").unwrap());

        WidgetNode::container(Vec::new())
            .with_style(base_style)
            .semantics(
                WidgetSemantics::new(sem_key, SemanticRole::Separator)
                    .with_label(format!("Resize split {}", self.split_id))
                    .with_value(format!("{:.2}", self.ratio)),
            )
    }
}

pub(super) struct DockSplitContainer {
    pub(super) split_id: String,
    pub(super) axis: DockSplitAxis,
    pub(super) ratio: f32,
    pub(super) known_span: Option<f32>,
    pub(super) state: Signal<DockLayoutState>,
    pub(super) on_resize: Option<SplitResizeCallback>,
    pub(super) first_node: RefCell<Option<WidgetNode>>,
    pub(super) second_node: RefCell<Option<WidgetNode>>,
}

impl Component for DockSplitContainer {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let drag: Rc<RefCell<Option<SplitDragSession>>> =
            ctx.use_state("split_drag", || Rc::new(RefCell::new(None)));
        let handle_press: HandlePressSlot =
            ctx.use_state("handle_press", || Rc::new(Cell::new(None)));

        let drag_ev = Rc::clone(&drag);
        let press_ev = Rc::clone(&handle_press);
        let axis = self.axis;
        let current_ratio = self.ratio;
        let known_span = self.known_span;
        let split_id = self.split_id.clone();
        let state = self.state;
        let on_resize = self.on_resize.clone();
        let container_id = ctx.widget_id();

        ctx.on_event(move |event| {
            let Event::Pointer(p) = event else {
                return EventPropagation::Continue;
            };
            match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    let Some(handle_local_opt) = press_ev.take() else {
                        return EventPropagation::Continue;
                    };
                    let start_pos = axis_coord(axis, p.position);
                    let usable_span = resolve_usable_span(
                        known_span,
                        axis,
                        current_ratio,
                        p.local_position,
                        handle_local_opt,
                    );
                    *drag_ev.borrow_mut() = Some(SplitDragSession {
                        pointer_id: p.pointer_id,
                        start_pos,
                        initial_ratio: current_ratio,
                        usable_span,
                    });
                    request_pointer_capture(p.pointer_id, container_id);
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let sess = *drag_ev.borrow();
                    if let Some(sess) = sess
                        && sess.pointer_id == p.pointer_id
                    {
                        let delta = axis_coord(axis, p.position) - sess.start_pos;
                        let next_ratio = sess.initial_ratio + delta / sess.usable_span;
                        apply_split_ratio(&state, &on_resize, &split_id, next_ratio);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    let active = drag_ev
                        .borrow()
                        .is_some_and(|s| s.pointer_id == p.pointer_id);
                    if active {
                        *drag_ev.borrow_mut() = None;
                        release_pointer_capture(p.pointer_id);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let first = self
            .first_node
            .borrow_mut()
            .take()
            .unwrap_or_else(WidgetNode::empty);
        let second = self
            .second_node
            .borrow_mut()
            .take()
            .unwrap_or_else(WidgetNode::empty);

        let pane_style = |grow: f32| Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            flex_grow: Some(grow.max(0.0)),
            flex_shrink: Some(1.0),
            flex_basis: Some(0.0),
            min_width: Some(0.0),
            min_height: Some(0.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        };

        let handle = WidgetNode::keyed_component(
            format!("dock-split-handle-{}", self.split_id),
            DockSplitHandle {
                split_id: self.split_id.clone(),
                axis: self.axis,
                ratio: self.ratio,
                state: self.state,
                on_resize: self.on_resize.clone(),
                handle_press,
            },
        );

        let flex_dir = match self.axis {
            DockSplitAxis::Horizontal => FlexDirection::Row,
            DockSplitAxis::Vertical => FlexDirection::Column,
        };

        WidgetNode::container(vec![
            WidgetNode::container(vec![first]).with_style(pane_style(self.ratio)),
            handle,
            WidgetNode::container(vec![second]).with_style(pane_style(1.0 - self.ratio)),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: flex_dir,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            flex_grow: Some(1.0),
            min_width: Some(0.0),
            min_height: Some(0.0),
            ..Style::default()
        })
    }
}

fn resolve_usable_span(
    known_span: Option<f32>,
    axis: DockSplitAxis,
    current_ratio: f32,
    container_local: Option<(f32, f32)>,
    handle_local: Option<(f32, f32)>,
) -> f32 {
    if let Some(span) = known_span.filter(|s| s.is_finite() && *s > 20.0) {
        return span;
    }
    if let (Some(cl), Some(hl)) = (container_local, handle_local)
        && current_ratio > 0.01
    {
        let first_pane = axis_coord(axis, cl) - axis_coord(axis, hl);
        if first_pane.is_finite() && first_pane > 1.0 {
            return (first_pane / current_ratio).max(40.0);
        }
    }
    DEFAULT_DRAG_SPAN_PX
}
