//! Modal sidebar / mobile bottom-sheet [`Drawer`] control backed by [`OverlaySpec::modal`].

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, BoxShadow, Color, CornerRadii, CursorShape, FlexAlign,
    FlexDirection, FlexLayout, FontWeight, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type NodeBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;
type VoidCallback = Rc<dyn Fn()>;

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

/// Edge presentation of a [`Drawer`] (desktop left/right sidebar or mobile bottom sheet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerSide {
    #[default]
    Left,
    Right,
    Bottom,
}

/// Modal [`Drawer`] supporting [`DrawerSide::Left`], [`DrawerSide::Right`], and
/// [`DrawerSide::Bottom`] (mobile bottom sheet) with Escape and backdrop dismissal.
pub struct Drawer {
    open: Signal<bool>,
    side: DrawerSide,
    title: Option<String>,
    size: f32,
    body: NodeBuilder,
    on_close: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Drawer {
    pub fn new(
        open: Signal<bool>,
        side: DrawerSide,
        body: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        let default_size = match side {
            DrawerSide::Left | DrawerSide::Right => 300.0,
            DrawerSide::Bottom => 260.0,
        };
        Self {
            open,
            side,
            title: None,
            size: default_size,
            body: Rc::new(body),
            on_close: None,
            semantic_key: None,
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(120.0);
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

struct DrawerCloseButton {
    open: Signal<bool>,
    on_close: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for DrawerCloseButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let open = self.open;
        let on_close = self.on_close.clone();
        ctx.on_event(move |event| {
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                if open.get() {
                    open.set(false);
                    if let Some(cb) = &on_close {
                        cb();
                    }
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut node = WidgetNode::container(vec![WidgetNode::text("×").with_style(Style {
            color: Some(tokens.text_primary),
            font_size: Some(15.0),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::new(2.0, 8.0, 2.0, 8.0)),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                width: 1.0,
                color: if ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Button).with_label("Close"),
            );
        }
        node
    }
}

impl Component for Drawer {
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
            Event::Keyboard(k) if k.key == Key::Escape && open_sig.get() => {
                open_sig.set(false);
                if let Some(cb) = &on_close {
                    cb();
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        if !self.open.get() {
            return WidgetNode::empty();
        }

        let tokens = current_theme_tokens();
        let mut children = Vec::new();

        if self.side == DrawerSide::Bottom {
            let handle =
                WidgetNode::container(vec![WidgetNode::container(Vec::new()).with_style(Style {
                    width: Some(36.0),
                    height: Some(4.0),
                    background_color: Some(tokens.border_normal),
                    corner_radius: Some(2.0),
                    ..Style::default()
                })])
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Center,
                        cross_align: FlexAlign::Center,
                        gap: 0.0,
                    })),
                    ..Style::default()
                });
            children.push(handle);
        }

        let close_key = self
            .semantic_key
            .as_ref()
            .and_then(|k| SemanticKey::new(format!("{}/close", k.as_str())).ok());
        let title_text = self.title.clone().unwrap_or_default();
        let header = WidgetNode::container(vec![
            WidgetNode::text(title_text).with_style(Style {
                color: Some(tokens.text_title),
                font_size: Some(15.0),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }),
            WidgetNode::keyed_component(
                "drawer-close",
                DrawerCloseButton {
                    open: self.open,
                    on_close: self.on_close.clone(),
                    semantic_key: close_key,
                },
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            ..Style::default()
        });
        children.push(header);
        children.push((self.body)(ctx));

        let edge_border = Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        };
        let (width, height, border_sides, corner_radii) = match self.side {
            DrawerSide::Left => (
                Some(self.size),
                None,
                BorderSides {
                    right: Some(edge_border),
                    ..BorderSides::default()
                },
                CornerRadii {
                    top_right: 10.0,
                    bottom_right: 10.0,
                    ..CornerRadii::default()
                },
            ),
            DrawerSide::Right => (
                Some(self.size),
                None,
                BorderSides {
                    left: Some(edge_border),
                    ..BorderSides::default()
                },
                CornerRadii {
                    top_left: 10.0,
                    bottom_left: 10.0,
                    ..CornerRadii::default()
                },
            ),
            DrawerSide::Bottom => (
                None,
                Some(self.size),
                BorderSides {
                    top: Some(edge_border),
                    ..BorderSides::default()
                },
                CornerRadii {
                    top_left: 14.0,
                    top_right: 14.0,
                    ..CornerRadii::default()
                },
            ),
        };

        let mut panel = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 10.0,
            })),
            width,
            height,
            min_width: (self.side == DrawerSide::Bottom).then_some(320.0),
            padding: Some(Insets::all(14.0)),
            background_color: Some(tokens.surface_popup),
            border_sides: Some(border_sides),
            corner_radii: Some(corner_radii),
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
            let label = self.title.clone().unwrap_or_else(|| "Drawer".into());
            panel = panel.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Dialog)
                    .with_label(label)
                    .with_state(SemanticState {
                        expanded: Some(true),
                        modal: true,
                        ..SemanticState::default()
                    }),
            );
        }

        WidgetNode::container(vec![WidgetNode::overlay(OverlaySpec::modal(), panel)])
    }
}
