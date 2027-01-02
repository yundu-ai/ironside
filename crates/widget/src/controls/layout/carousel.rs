//! Horizontal swipeable [`Carousel`] with pointer capture, velocity clamping, and spring snapping.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Transform};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow,
    Style,
};
use ironside_engine::runtime::{
    CoverflowCarouselState, release_pointer_capture, request_pointer_capture,
    schedule_unowned_timer,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

const FRAME_MS: u64 = 16;
const MAX_DRAG_VELOCITY: f32 = 4000.0;

#[derive(Clone)]
struct CarouselNav {
    item_count: usize,
    state: Signal<CoverflowCarouselState>,
    active_index: Signal<usize>,
    tick_ms: Signal<u64>,
    animating: Signal<bool>,
    on_change: Option<Rc<dyn Fn(usize)>>,
}

impl CarouselNav {
    fn start_animation(&self) {
        if self.animating.get_untracked() {
            return;
        }
        self.animating.set(true);
        let nav = self.clone();
        if schedule_unowned_timer(Duration::from_millis(FRAME_MS), move || step_animation(nav))
            .is_none()
        {
            self.animating.set(false);
        }
    }

    fn commit_index(&self, target: usize) {
        let clamped = target.min(self.item_count.saturating_sub(1));
        if self.active_index.get_untracked() != clamped {
            self.active_index.set(clamped);
            if let Some(cb) = &self.on_change {
                cb(clamped);
            }
        }
    }

    fn select(&self, target: usize) {
        if self.item_count == 0 {
            return;
        }
        let clamped = target.min(self.item_count - 1);
        let now = self.tick_ms.get_untracked();
        self.state.update(|s| s.select(clamped, now));
        self.start_animation();
        self.commit_index(clamped);
    }

    fn step_by(&self, delta: isize) {
        let cur = self.active_index.get_untracked() as isize;
        let max_idx = self.item_count.saturating_sub(1) as isize;
        self.select((cur + delta).clamp(0, max_idx) as usize);
    }
}

fn step_animation(nav: CarouselNav) {
    let next_ms = nav.tick_ms.get_untracked().saturating_add(FRAME_MS);
    nav.tick_ms.set(next_ms);
    if nav.state.update(|s| s.step(next_ms)) {
        let next = nav.clone();
        if schedule_unowned_timer(Duration::from_millis(FRAME_MS), move || {
            step_animation(next)
        })
        .is_none()
        {
            nav.animating.set(false);
        }
    } else {
        nav.animating.set(false);
    }
}

fn flex_style(direction: FlexDirection, main_align: FlexAlign, gap: f32) -> Style {
    Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction,
            main_align,
            cross_align: FlexAlign::Center,
            gap,
        })),
        ..Style::default()
    }
}

/// Horizontal swipeable carousel backed by [`CoverflowCarouselState`] spring physics.
///
/// Captures the active pointer on drag start so outer scroll containers never steal horizontal
/// swipes, clamps release velocity, and drives smooth spring settlement via
/// [`schedule_unowned_timer`].
pub struct Carousel {
    items: RefCell<Vec<WidgetNode>>,
    nav: CarouselNav,
    item_width: f32,
    item_height: f32,
    gap: f32,
    show_dots: bool,
    show_arrows: bool,
    semantic_key: Option<SemanticKey>,
    drag_last_x: Signal<Option<f32>>,
    drag_velocity: Signal<f32>,
}

impl Carousel {
    /// Creates a new [`Carousel`] displaying `items` synchronized with `active_index`.
    pub fn new(items: Vec<WidgetNode>, active_index: Signal<usize>) -> Self {
        let count = items.len();
        let mut state = CoverflowCarouselState::new(count);
        if count > 0 {
            let initial = active_index.get_untracked().min(count - 1);
            if initial > 0 {
                state.select(initial, 0);
                state.step(10_000);
            }
        }
        let nav = CarouselNav {
            item_count: count,
            state: Signal::new(state),
            active_index,
            tick_ms: Signal::new(0),
            animating: Signal::new(false),
            on_change: None,
        };
        Self {
            items: RefCell::new(items),
            nav,
            item_width: 280.0,
            item_height: 180.0,
            gap: 16.0,
            show_dots: true,
            show_arrows: true,
            semantic_key: None,
            drag_last_x: Signal::new(None),
            drag_velocity: Signal::new(0.0),
        }
    }

    /// Sets each carousel card's logical width and height in pixels.
    pub fn item_size(mut self, width: f32, height: f32) -> Self {
        self.item_width = width.max(40.0);
        self.item_height = height.max(40.0);
        self
    }

    /// Sets the horizontal gap between adjacent cards in logical pixels.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }
    /// Toggles the morphing pagination dots below the carousel.
    pub fn show_dots(mut self, show: bool) -> Self {
        self.show_dots = show;
        self
    }
    /// Toggles previous/next arrow buttons flanking the pagination bar.
    pub fn show_arrows(mut self, show: bool) -> Self {
        self.show_arrows = show;
        self
    }
    /// Registers a callback fired whenever the active card index changes.
    pub fn on_change(mut self, cb: impl Fn(usize) + 'static) -> Self {
        self.nav.on_change = Some(Rc::new(cb));
        self
    }
    /// Assigns an optional [`SemanticKey`] to the carousel root region.
    pub fn with_semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct CarouselDot {
    index: usize,
    nav: CarouselNav,
}

impl Component for CarouselDot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let (idx, nav) = (self.index, self.nav.clone());
        ctx.on_event(move |event| match event {
            Event::Pointer(p)
                if p.kind == PointerEventKind::Down && p.button == PointerButton::Left =>
            {
                nav.select(idx);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });
        let tokens = current_theme_tokens();
        let active = self.nav.active_index.get() == idx;
        WidgetNode::container(Vec::new()).with_style(Style {
            width: Some(self.nav.state.with(|s| s.pagination_dot_width(idx))),
            height: Some(6.0),
            corner_radius: Some(3.0),
            background_color: Some(if active {
                tokens.accent_primary
            } else {
                tokens.border_normal
            }),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

struct CarouselArrow {
    label: &'static str,
    delta: isize,
    nav: CarouselNav,
}

impl Component for CarouselArrow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let (delta, nav) = (self.delta, self.nav.clone());
        ctx.on_event(move |event| match event {
            Event::Pointer(p)
                if p.kind == PointerEventKind::Down && p.button == PointerButton::Left =>
            {
                nav.step_by(delta);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });
        let tokens = current_theme_tokens();
        WidgetNode::container(vec![WidgetNode::text(self.label).with_style(Style {
            color: Some(tokens.text_primary),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                color: tokens.border_normal,
                width: 1.0,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

impl Component for Carousel {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let stride = (self.item_width + self.gap).max(1.0);
        let nav = self.nav.clone();
        let ev_nav = nav.clone();
        let last_x = self.drag_last_x;
        let vel_sig = self.drag_velocity;

        ctx.on_event(move |event| match event {
            Event::Pointer(p) => match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    request_pointer_capture(p.pointer_id, p.widget_id);
                    last_x.set(Some(p.position.0));
                    vel_sig.set(0.0);
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let Some(prev_x) = last_x.get_untracked() else {
                        return EventPropagation::Continue;
                    };
                    let dx = p.position.0 - prev_x;
                    last_x.set(Some(p.position.0));
                    vel_sig.set((dx * 60.0).clamp(-MAX_DRAG_VELOCITY, MAX_DRAG_VELOCITY));
                    let now = ev_nav.tick_ms.get_untracked();
                    ev_nav.state.update(|s| s.drag_by(dx, stride, now));
                    EventPropagation::Stop
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    if last_x.get_untracked().is_none() {
                        return EventPropagation::Continue;
                    }
                    release_pointer_capture(p.pointer_id);
                    last_x.set(None);
                    let vel = vel_sig
                        .get_untracked()
                        .clamp(-MAX_DRAG_VELOCITY, MAX_DRAG_VELOCITY);
                    let now = ev_nav.tick_ms.get_untracked();
                    let next = ev_nav.state.update(|s| s.release(vel, stride, now));
                    ev_nav.start_animation();
                    ev_nav.commit_index(next);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            Event::Keyboard(k) => match k.key {
                Key::ArrowRight => {
                    ev_nav.step_by(1);
                    EventPropagation::Stop
                }
                Key::ArrowLeft => {
                    ev_nav.step_by(-1);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let snapshot = self.nav.state.get_untracked();
        let cards: Vec<WidgetNode> = std::mem::take(&mut *self.items.borrow_mut())
            .into_iter()
            .enumerate()
            .map(|(idx, child)| {
                let pose = snapshot.card_pose(idx);
                WidgetNode::container(vec![child]).with_style(Style {
                    width: Some(self.item_width),
                    height: Some(self.item_height),
                    flex_shrink: Some(0.0),
                    opacity: Some(pose.opacity),
                    z_index: Some(pose.z_order),
                    transform: Some(Transform::translate(-snapshot.position() * stride, 0.0)),
                    background_color: Some(tokens.surface_panel),
                    corner_radius: Some(12.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::default()
                })
            })
            .collect();

        let mut track_style = flex_style(FlexDirection::Row, FlexAlign::Start, self.gap);
        track_style.width = Some(self.item_width);
        track_style.height = Some(self.item_height);
        track_style.overflow = Some(Overflow::Clip);
        let mut root_children = vec![WidgetNode::container(cards).with_style(track_style)];
        if self.show_dots || self.show_arrows {
            let mut controls = Vec::new();
            if self.show_arrows {
                controls.push(WidgetNode::component(CarouselArrow {
                    label: "‹",
                    delta: -1,
                    nav: nav.clone(),
                }));
            }
            if self.show_dots {
                let dots = (0..nav.item_count)
                    .map(|index| {
                        WidgetNode::component(CarouselDot {
                            index,
                            nav: nav.clone(),
                        })
                    })
                    .collect();
                controls.push(WidgetNode::container(dots).with_style(flex_style(
                    FlexDirection::Row,
                    FlexAlign::Center,
                    6.0,
                )));
            }
            if self.show_arrows {
                controls.push(WidgetNode::component(CarouselArrow {
                    label: "›",
                    delta: 1,
                    nav,
                }));
            }
            root_children.push(WidgetNode::container(controls).with_style(flex_style(
                FlexDirection::Row,
                FlexAlign::Center,
                10.0,
            )));
        }

        let mut node = WidgetNode::container(root_children).with_style(flex_style(
            FlexDirection::Column,
            FlexAlign::Start,
            10.0,
        ));
        if let Some(key) = &self.semantic_key {
            node = node.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Region));
        }
        node
    }
}
