//! Overlay-backed production controls: [`Dialog`], [`Tooltip`], [`Popover`], and re-exported [`DropdownMenu`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, OverlaySpec, PointerEventKind, WidgetNode,
    WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, BoxShadow, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight,
    LayoutMode, Style,
};
use ironside_engine::runtime::TooltipDelay;
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

pub use super::menu::{DropdownMenu, MenuItem};

type NodeBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;
type ActionsBuilder = Rc<dyn Fn(&mut BuildContext) -> Vec<WidgetNode>>;
type VoidCallback = Rc<dyn Fn()>;

/// Modal [`Dialog`] backed by [`OverlaySpec::modal`] with backdrop, title, body, actions, and
/// Escape/outside-click dismissal.
pub struct Dialog {
    open: Signal<bool>,
    title: String,
    body: NodeBuilder,
    actions: Option<ActionsBuilder>,
    width: f32,
    on_close: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Dialog {
    pub fn new(
        open: Signal<bool>,
        title: impl Into<String>,
        body: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            open,
            title: title.into(),
            body: Rc::new(body),
            actions: None,
            width: 420.0,
            on_close: None,
            semantic_key: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(160.0);
        self
    }

    pub fn actions(
        mut self,
        builder: impl Fn(&mut BuildContext) -> Vec<WidgetNode> + 'static,
    ) -> Self {
        self.actions = Some(Rc::new(builder));
        self
    }

    pub fn on_close(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Dialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let open_sig = self.open;
        let on_close = self.on_close.clone();
        ctx.on_event(move |event| match event {
            Event::Dismiss(_) => {
                if open_sig.get() {
                    open_sig.set(false);
                    if let Some(cb) = &on_close {
                        cb();
                    }
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            _ => EventPropagation::Continue,
        });

        if !self.open.get() {
            return WidgetNode::empty();
        }

        let tokens = current_theme_tokens();
        let title_node = WidgetNode::text(self.title.clone()).with_style(Style {
            color: Some(tokens.text_title),
            font_size: Some(16.0),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        });
        let body_node = (self.body)(ctx);

        let mut panel_children = vec![title_node, body_node];
        if let Some(actions_builder) = &self.actions {
            let action_nodes = actions_builder(ctx);
            if !action_nodes.is_empty() {
                panel_children.push(WidgetNode::container(action_nodes).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::End,
                        cross_align: FlexAlign::Center,
                        gap: 8.0,
                    })),
                    ..Style::default()
                }));
            }
        }

        let mut card = WidgetNode::container(panel_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 12.0,
            })),
            width: Some(self.width),
            padding: Some(Insets::all(16.0)),
            background_color: Some(tokens.surface_popup),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            box_shadow: Some(BoxShadow {
                offset_x: 0.0,
                offset_y: 8.0,
                blur_radius: 24.0,
                spread_radius: 0.0,
                color: Color::rgba(0, 0, 0, 140),
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            card = card.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Dialog)
                    .with_label(self.title.clone())
                    .with_state(SemanticState {
                        expanded: Some(true),
                        ..SemanticState::default()
                    }),
            );
        }

        WidgetNode::overlay(OverlaySpec::modal(), card)
    }
}

/// Hover/focus-triggered [`Tooltip`] wrapping a trigger child node, governed by [`TooltipDelay`].
pub struct Tooltip {
    text: String,
    child: NodeBuilder,
    visible: Option<Signal<bool>>,
    delay: Duration,
    semantic_key: Option<SemanticKey>,
}

impl Tooltip {
    pub fn new(
        text: impl Into<String>,
        child: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            text: text.into(),
            child: Rc::new(child),
            visible: None,
            delay: TooltipDelay::DEFAULT_DELAY,
            semantic_key: None,
        }
    }

    /// Sets the hover delay before showing the tooltip (defaults to [`TooltipDelay::DEFAULT_DELAY`]).
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Sets the hover delay in milliseconds before showing the tooltip.
    pub fn delay_ms(self, delay_ms: u64) -> Self {
        self.delay(Duration::from_millis(delay_ms))
    }

    pub fn visible_signal(mut self, visible: Signal<bool>) -> Self {
        self.visible = Some(visible);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Tooltip {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let visible_state = self
            .visible
            .unwrap_or_else(|| ctx.use_state("visible", || Signal::new(false)));
        let delay = self.delay;
        let delay_ctrl = ctx.use_state("delay_controller", || {
            Rc::new(RefCell::new(TooltipDelay::new(delay, visible_state)))
        });
        let vis = visible_state;
        ctx.on_event(move |event| match event {
            Event::Pointer(p) if p.kind == PointerEventKind::Enter => {
                delay_ctrl.borrow_mut().on_hover_enter_deferred();
                EventPropagation::Continue
            }
            Event::Pointer(p)
                if matches!(
                    p.kind,
                    PointerEventKind::Leave | PointerEventKind::Down | PointerEventKind::Cancel
                ) =>
            {
                delay_ctrl.borrow_mut().on_hover_leave_deferred();
                EventPropagation::Continue
            }
            Event::FocusIn(_) => {
                delay_ctrl.borrow_mut().cancel_pending_deferred();
                vis.set(true);
                EventPropagation::Continue
            }
            Event::FocusOut(_) => {
                delay_ctrl.borrow_mut().on_hover_leave_deferred();
                EventPropagation::Continue
            }
            Event::Focus(f) => {
                if f.focused {
                    delay_ctrl.borrow_mut().cancel_pending_deferred();
                    vis.set(true);
                } else {
                    delay_ctrl.borrow_mut().on_hover_leave_deferred();
                }
                EventPropagation::Continue
            }
            Event::Dismiss(_) => {
                delay_ctrl.borrow_mut().on_hover_leave_deferred();
                EventPropagation::Continue
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let mut children = vec![(self.child)(ctx)];
        if visible_state.get() {
            let mut tip =
                WidgetNode::container(vec![WidgetNode::text(self.text.clone()).with_style(
                    Style {
                        color: Some(tokens.text_primary),
                        font_size: Some(12.0),
                        ..Style::empty()
                    },
                )])
                .with_style(Style {
                    padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
                    background_color: Some(tokens.surface_popup),
                    border: Some(Border {
                        width: 1.0,
                        color: tokens.border_normal,
                        style: BorderStyle::Solid,
                    }),
                    corner_radius: Some(4.0),
                    ..Style::default()
                });
            if let Some(key) = &self.semantic_key {
                tip = tip.semantics(
                    WidgetSemantics::new(key.clone(), SemanticRole::Tooltip)
                        .with_label(self.text.clone()),
                );
            }
            children.push(WidgetNode::overlay(OverlaySpec::tooltip(), tip));
        }

        WidgetNode::container(children)
    }
}

/// Controlled [`Popover`] anchoring floating content to a trigger child with automatic dismiss.
pub struct Popover {
    open: Signal<bool>,
    trigger: NodeBuilder,
    content: NodeBuilder,
    semantic_key: Option<SemanticKey>,
}

impl Popover {
    pub fn new(
        open: Signal<bool>,
        trigger: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
        content: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            open,
            trigger: Rc::new(trigger),
            content: Rc::new(content),
            semantic_key: None,
        }
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Popover {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let open_sig = self.open;
        ctx.on_event(move |event| match event {
            Event::Dismiss(_) => {
                if open_sig.get() {
                    open_sig.set(false);
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let mut children = vec![(self.trigger)(ctx)];
        if self.open.get() {
            let mut panel = WidgetNode::container(vec![(self.content)(ctx)]).with_style(Style {
                padding: Some(Insets::all(8.0)),
                background_color: Some(tokens.surface_popup),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(6.0),
                box_shadow: Some(BoxShadow {
                    offset_x: 0.0,
                    offset_y: 4.0,
                    blur_radius: 14.0,
                    spread_radius: 0.0,
                    color: Color::rgba(0, 0, 0, 110),
                }),
                ..Style::default()
            });
            if let Some(key) = &self.semantic_key {
                panel = panel.semantics(
                    WidgetSemantics::new(key.clone(), SemanticRole::Popover).with_state(
                        SemanticState {
                            expanded: Some(true),
                            ..SemanticState::default()
                        },
                    ),
                );
            }
            children.push(WidgetNode::overlay(OverlaySpec::popover(), panel));
        }

        WidgetNode::container(children)
    }
}
