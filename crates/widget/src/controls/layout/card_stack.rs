//! Draggable stacked card deck ([`CardStack`]) with depth transforms and threshold swipe dismiss.

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Transform};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Position,
    Style,
};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

/// Swipe dismissal direction emitted by [`CardStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    Left,
    Right,
}

/// Computes `(translate_y, scale, opacity)` for a card at stack `depth` (`0` = front card).
///
/// As the front card is dragged horizontally by `drag_dx`, underlying cards subtly lift, scale up,
/// and brighten toward the front-card pose.
pub fn card_stack_transform(depth: usize, drag_dx: f32) -> (f32, f32, f32) {
    let lift = (drag_dx.abs() / 160.0).clamp(0.0, 1.0);
    let effective_depth = (depth as f32 - lift).max(0.0);
    let translate_y = effective_depth * 10.0;
    let scale = (1.0 - effective_depth * 0.05).clamp(0.75, 1.0);
    let opacity = (1.0 - effective_depth * 0.18).clamp(0.25, 1.0);
    (translate_y, scale, opacity)
}

/// Draggable stacked card deck (`DragGesture` style) with pointer capture and depth stacking.
pub struct CardStack {
    cards: RefCell<Vec<WidgetNode>>,
    card_count: usize,
    current_index: Signal<usize>,
    card_width: f32,
    card_height: f32,
    visible_depth: usize,
    swipe_threshold: f32,
    on_swipe: Option<Rc<dyn Fn(usize, SwipeDirection)>>,
    semantic_key: Option<SemanticKey>,
    drag_start_x: Signal<Option<f32>>,
    drag_dx: Signal<f32>,
}

impl CardStack {
    /// Creates a new [`CardStack`] displaying `cards` starting at `current_index`.
    pub fn new(cards: Vec<WidgetNode>, current_index: Signal<usize>) -> Self {
        let count = cards.len();
        Self {
            cards: RefCell::new(cards),
            card_count: count,
            current_index,
            card_width: 300.0,
            card_height: 400.0,
            visible_depth: 3,
            swipe_threshold: 100.0,
            on_swipe: None,
            semantic_key: None,
            drag_start_x: Signal::new(None),
            drag_dx: Signal::new(0.0),
        }
    }

    /// Sets the logical width and height of each card in the deck.
    pub fn card_size(mut self, width: f32, height: f32) -> Self {
        self.card_width = width.max(60.0);
        self.card_height = height.max(60.0);
        self
    }

    /// Sets how many cards (including the active top card) are rendered simultaneously.
    pub fn visible_depth(mut self, depth: usize) -> Self {
        self.visible_depth = depth.max(1);
        self
    }

    /// Sets the horizontal drag distance in pixels required to dismiss the top card.
    pub fn swipe_threshold(mut self, threshold: f32) -> Self {
        self.swipe_threshold = threshold.max(20.0);
        self
    }

    /// Registers a callback invoked with `(dismissed_index, direction)` when a card is swiped.
    pub fn on_swipe(mut self, callback: impl Fn(usize, SwipeDirection) + 'static) -> Self {
        self.on_swipe = Some(Rc::new(callback));
        self
    }

    /// Assigns an optional [`SemanticKey`] to the deck region.
    pub fn with_semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

fn dismiss_top_card(
    dir: SwipeDirection,
    card_count: usize,
    current_sig: &Signal<usize>,
    on_swipe: &Option<Rc<dyn Fn(usize, SwipeDirection)>>,
) {
    let cur = current_sig.get_untracked();
    if cur >= card_count {
        return;
    }
    current_sig.set((cur + 1).min(card_count));
    if let Some(cb) = on_swipe {
        cb(cur, dir);
    }
}

struct DeckStatus {
    card_count: usize,
    current_index: Signal<usize>,
}

impl Component for DeckStatus {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let cur = self.current_index.get().min(self.card_count);
        let label = if cur >= self.card_count {
            format!("{}/{} · done", self.card_count, self.card_count)
        } else {
            format!("{}/{}", cur + 1, self.card_count)
        };
        WidgetNode::text(label).with_style(Style {
            color: Some(tokens.text_muted),
            font_size: Some(12.0),
            ..Style::empty()
        })
    }
}

impl Component for CardStack {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let card_count = self.card_count;
        let threshold = self.swipe_threshold;
        let current_sig = self.current_index;
        let start_x_sig = self.drag_start_x;
        let dx_sig = self.drag_dx;
        let on_swipe = self.on_swipe.clone();

        ctx.on_event(move |event| match event {
            Event::Pointer(p) => match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    request_pointer_capture(p.pointer_id, p.widget_id);
                    start_x_sig.set(Some(p.position.0));
                    dx_sig.set(0.0);
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let Some(start_x) = start_x_sig.get_untracked() else {
                        return EventPropagation::Continue;
                    };
                    dx_sig.set(p.position.0 - start_x);
                    EventPropagation::Stop
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    if start_x_sig.get_untracked().is_none() {
                        return EventPropagation::Continue;
                    }
                    release_pointer_capture(p.pointer_id);
                    let dx = dx_sig.get_untracked();
                    start_x_sig.set(None);
                    dx_sig.set(0.0);
                    if dx <= -threshold {
                        dismiss_top_card(SwipeDirection::Left, card_count, &current_sig, &on_swipe);
                    } else if dx >= threshold {
                        dismiss_top_card(
                            SwipeDirection::Right,
                            card_count,
                            &current_sig,
                            &on_swipe,
                        );
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            Event::Keyboard(k) => {
                let dir = match k.key {
                    Key::ArrowLeft => SwipeDirection::Left,
                    Key::ArrowRight => SwipeDirection::Right,
                    _ => return EventPropagation::Continue,
                };
                dismiss_top_card(dir, card_count, &current_sig, &on_swipe);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let start_idx = self.current_index.get_untracked();
        let drag_dx = self.drag_dx.get_untracked();
        let mut raw_cards = std::mem::take(&mut *self.cards.borrow_mut());
        let visible_slice: Vec<(usize, WidgetNode)> = if start_idx < raw_cards.len() {
            raw_cards
                .drain(start_idx..)
                .take(self.visible_depth)
                .enumerate()
                .collect()
        } else {
            Vec::new()
        };

        let mut layers = Vec::with_capacity(visible_slice.len());
        for (depth, card) in visible_slice.into_iter().rev() {
            let (ty, scale, opacity) = card_stack_transform(depth, drag_dx);
            let tx = if depth == 0 { drag_dx } else { 0.0 };
            let transform = if depth == 0 {
                Transform::translate(tx, ty)
            } else {
                Transform {
                    a: scale,
                    d: scale,
                    e: tx,
                    f: ty,
                    ..Transform::identity()
                }
            };
            layers.push(WidgetNode::container(vec![card]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(Some(0.0), None, None, Some(0.0))),
                width: Some(self.card_width),
                height: Some(self.card_height),
                opacity: Some(opacity),
                z_index: Some((self.visible_depth - depth) as i32),
                transform: Some(transform),
                background_color: Some(tokens.surface_panel),
                border: Some(Border {
                    color: tokens.border_normal,
                    width: 1.0,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(16.0),
                overflow: Some(Overflow::Clip),
                ..Style::default()
            }));
        }

        let deck_box = WidgetNode::container(layers).with_style(Style {
            width: Some(self.card_width),
            height: Some(self.card_height + (self.visible_depth.saturating_sub(1) as f32) * 10.0),
            position: Some(Position::Relative),
            ..Style::default()
        });

        let status = WidgetNode::component(DeckStatus {
            card_count: self.card_count,
            current_index: self.current_index,
        });

        let mut node = WidgetNode::container(vec![deck_box, status]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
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
