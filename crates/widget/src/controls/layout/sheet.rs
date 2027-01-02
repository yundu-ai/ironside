//! iOS-style bottom sheet modal component ([`Sheet`]) with detent sizing and scrim dismissal.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, DismissPolicy, Event, EventPropagation, Key, OverlaySpec,
    PointerButton, PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, BoxShadow, Color, CornerRadii, CursorShape, FlexAlign,
    FlexDirection, FlexLayout, FontWeight, LayoutMode, Overflow, Position, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type NodeBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;
type VoidCallback = Rc<dyn Fn()>;

const DEFAULT_CORNER_RADIUS: f32 = 16.0;
const DEFAULT_VIEWPORT_HEIGHT: f32 = 800.0;
const SCRIM_COLOR: Color = Color::rgba(0, 0, 0, 115);

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

fn flex_layout(
    direction: FlexDirection,
    main_align: FlexAlign,
    cross_align: FlexAlign,
    gap: f32,
) -> LayoutMode {
    LayoutMode::Flex(FlexLayout {
        direction,
        main_align,
        cross_align,
        gap,
    })
}

fn dismiss_sheet(open: &Signal<bool>, on_dismiss: &Option<VoidCallback>) {
    if open.get() {
        open.set(false);
        if let Some(cb) = on_dismiss {
            cb();
        }
    }
}

/// Height detent preset for a bottom [`Sheet`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SheetDetent {
    /// Half of the viewport height (`0.5`).
    #[default]
    Medium,
    /// Nearly full height (`0.9`).
    Large,
    /// Custom fraction of the viewport height, clamped to `[0.1, 1.0]`.
    Fraction(f32),
    /// Sizes naturally to fit its content.
    Auto,
}

impl SheetDetent {
    /// Resolves this detent to a logical height in pixels for `viewport_height`.
    ///
    /// Returns `None` for [`SheetDetent::Auto`] or non-positive / non-finite heights.
    pub fn resolve_height(self, viewport_height: f32) -> Option<f32> {
        if !viewport_height.is_finite() || viewport_height <= 0.0 {
            return None;
        }
        let fraction = match self {
            Self::Medium => 0.5,
            Self::Large => 0.9,
            Self::Fraction(f) if f.is_finite() => f.clamp(0.1, 1.0),
            Self::Fraction(_) => 0.5,
            Self::Auto => return None,
        };
        Some(viewport_height * fraction)
    }
}

/// iOS-style bottom sheet modal component backed by [`OverlaySpec::modal`].
///
/// Body children are stored as reactive builders (`Rc<dyn Fn(&mut BuildContext) -> WidgetNode>`)
/// so the sheet rebuilds cleanly across signal and theme changes.
pub struct Sheet {
    open: Signal<bool>,
    title: Option<String>,
    detent: SheetDetent,
    show_grab_handle: bool,
    dismiss_on_scrim: bool,
    corner_radius: f32,
    viewport_height: f32,
    content: Vec<NodeBuilder>,
    on_dismiss: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Sheet {
    pub fn new(open: Signal<bool>) -> Self {
        Self {
            open,
            title: None,
            detent: SheetDetent::default(),
            show_grab_handle: true,
            dismiss_on_scrim: true,
            corner_radius: DEFAULT_CORNER_RADIUS,
            viewport_height: DEFAULT_VIEWPORT_HEIGHT,
            content: Vec::new(),
            on_dismiss: None,
            semantic_key: None,
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
    pub fn detent(mut self, detent: SheetDetent) -> Self {
        self.detent = detent;
        self
    }
    pub fn show_grab_handle(mut self, show: bool) -> Self {
        self.show_grab_handle = show;
        self
    }
    pub fn dismiss_on_scrim(mut self, dismiss: bool) -> Self {
        self.dismiss_on_scrim = dismiss;
        self
    }
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius.max(0.0);
        self
    }
    pub fn viewport_height(mut self, height: f32) -> Self {
        self.viewport_height = height.max(0.0);
        self
    }
    /// Appends a reactive body child builder to the sheet content.
    pub fn child(mut self, builder: impl Fn(&mut BuildContext) -> WidgetNode + 'static) -> Self {
        self.content.push(Rc::new(builder));
        self
    }
    /// Replaces the sheet body with reactive child builders.
    pub fn content(
        mut self,
        builders: impl IntoIterator<Item = Box<dyn Fn(&mut BuildContext) -> WidgetNode>>,
    ) -> Self {
        self.content = builders.into_iter().map(Rc::from).collect();
        self
    }
    pub fn on_dismiss(mut self, f: impl Fn() + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct SheetScrim {
    open: Signal<bool>,
    dismiss_on_scrim: bool,
    on_dismiss: Option<VoidCallback>,
}

impl Component for SheetScrim {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let open = self.open;
        let on_dismiss = self.on_dismiss.clone();
        let dismiss_on_scrim = self.dismiss_on_scrim;
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                if dismiss_on_scrim {
                    dismiss_sheet(&open, &on_dismiss);
                }
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });

        WidgetNode::container(Vec::new()).with_style(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(0.0), Some(0.0), Some(0.0), Some(0.0))),
            background_color: Some(SCRIM_COLOR),
            cursor: Some(if self.dismiss_on_scrim {
                CursorShape::Pointer
            } else {
                CursorShape::Default
            }),
            ..Style::default()
        })
    }
}

struct SheetCloseButton {
    open: Signal<bool>,
    on_dismiss: Option<VoidCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for SheetCloseButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let open = self.open;
        let on_dismiss = self.on_dismiss.clone();
        ctx.on_event(move |event| {
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                dismiss_sheet(&open, &on_dismiss);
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
            corner_radius: Some(6.0),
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

impl Component for Sheet {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let open_sig = self.open;
        let on_dismiss = self.on_dismiss.clone();
        ctx.on_event(move |event| match event {
            Event::Dismiss(_) if open_sig.get() => {
                dismiss_sheet(&open_sig, &on_dismiss);
                EventPropagation::Stop
            }
            Event::Keyboard(k) if k.key == Key::Escape && open_sig.get() => {
                dismiss_sheet(&open_sig, &on_dismiss);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        if !self.open.get() {
            return WidgetNode::empty();
        }

        let tokens = current_theme_tokens();
        let mut card_children = Vec::new();
        if self.show_grab_handle {
            let pill = WidgetNode::container(Vec::new()).with_style(Style {
                width: Some(36.0),
                height: Some(4.0),
                background_color: Some(tokens.border_normal),
                corner_radius: Some(2.0),
                ..Style::default()
            });
            card_children.push(WidgetNode::container(vec![pill]).with_style(Style {
                layout: Some(flex_layout(
                    FlexDirection::Row,
                    FlexAlign::Center,
                    FlexAlign::Center,
                    0.0,
                )),
                padding: Some(Insets::new(2.0, 0.0, 2.0, 0.0)),
                ..Style::default()
            }));
        }

        if let Some(title) = &self.title {
            let close_key = self
                .semantic_key
                .as_ref()
                .and_then(|k| SemanticKey::new(format!("{}/close", k.as_str())).ok());
            card_children.push(
                WidgetNode::container(vec![
                    WidgetNode::text(title.clone()).with_style(Style {
                        color: Some(tokens.text_title),
                        font_size: Some(16.0),
                        font_weight: Some(FontWeight::Bold),
                        ..Style::empty()
                    }),
                    WidgetNode::keyed_component(
                        "sheet-close",
                        SheetCloseButton {
                            open: self.open,
                            on_dismiss: self.on_dismiss.clone(),
                            semantic_key: close_key,
                        },
                    ),
                ])
                .with_style(Style {
                    layout: Some(flex_layout(
                        FlexDirection::Row,
                        FlexAlign::SpaceBetween,
                        FlexAlign::Center,
                        8.0,
                    )),
                    padding: Some(Insets::new(0.0, 0.0, 6.0, 0.0)),
                    ..Style::default()
                }),
            );
        }

        let body_nodes: Vec<WidgetNode> = self.content.iter().map(|b| b(ctx)).collect();
        card_children.push(WidgetNode::container(body_nodes).with_style(Style {
            layout: Some(flex_layout(
                FlexDirection::Column,
                FlexAlign::Start,
                FlexAlign::Stretch,
                10.0,
            )),
            flex_grow: Some(1.0),
            overflow_y: Some(Overflow::Scroll),
            ..Style::default()
        }));

        let top_border = Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        };
        let mut card = WidgetNode::container(card_children).with_style(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(None, Some(0.0), Some(0.0), Some(0.0))),
            layout: Some(flex_layout(
                FlexDirection::Column,
                FlexAlign::Start,
                FlexAlign::Stretch,
                10.0,
            )),
            height: self.detent.resolve_height(self.viewport_height),
            padding: Some(Insets::new(10.0, 16.0, 16.0, 16.0)),
            background_color: Some(tokens.surface_popup),
            border_sides: Some(BorderSides {
                top: Some(top_border),
                ..BorderSides::default()
            }),
            corner_radii: Some(CornerRadii {
                top_left: self.corner_radius,
                top_right: self.corner_radius,
                ..CornerRadii::default()
            }),
            box_shadow: Some(BoxShadow {
                offset_x: 0.0,
                offset_y: -6.0,
                blur_radius: 24.0,
                spread_radius: 0.0,
                color: Color::rgba(0, 0, 0, 120),
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let label = self.title.clone().unwrap_or_else(|| "Sheet".into());
            card = card.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Dialog)
                    .with_label(label)
                    .with_state(SemanticState {
                        expanded: Some(true),
                        modal: true,
                        ..SemanticState::default()
                    }),
            );
        }

        let wrapper = WidgetNode::container(vec![
            WidgetNode::keyed_component(
                "sheet-scrim",
                SheetScrim {
                    open: self.open,
                    dismiss_on_scrim: self.dismiss_on_scrim,
                    on_dismiss: self.on_dismiss.clone(),
                },
            ),
            card,
        ])
        .with_style(Style {
            width_percent: Some(100.0),
            height_percent: Some(100.0),
            ..Style::default()
        });

        let dismiss = if self.dismiss_on_scrim {
            DismissPolicy::all()
        } else {
            DismissPolicy::escape_only()
        };
        let spec = OverlaySpec::modal()
            .with_backdrop(None)
            .with_dismiss(dismiss);
        WidgetNode::container(vec![WidgetNode::overlay(spec, wrapper)])
    }
}
