//! Clickable path trail [`Breadcrumb`] and [`BreadcrumbItem`] control.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    CursorShape, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode, Style,
};

use crate::theme::current_theme_tokens;

type SelectCallback = Rc<dyn Fn(String)>;

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

/// Single segment in a [`Breadcrumb`] trail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreadcrumbItem {
    pub id: String,
    pub label: String,
}

impl BreadcrumbItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Horizontal navigation path separated by `"/"` (or a custom separator).
pub struct Breadcrumb {
    items: Vec<BreadcrumbItem>,
    separator: String,
    on_select: Option<SelectCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Breadcrumb {
    pub fn new(items: Vec<BreadcrumbItem>) -> Self {
        Self {
            items,
            separator: "/".into(),
            on_select: None,
            semantic_key: None,
        }
    }

    pub fn separator(mut self, separator: impl Into<String>) -> Self {
        self.separator = separator.into();
        self
    }

    pub fn on_select(mut self, f: impl Fn(String) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct BreadcrumbLink {
    item: BreadcrumbItem,
    is_current: bool,
    on_select: Option<SelectCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for BreadcrumbLink {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.is_current);
        let is_current = self.is_current;
        let id = self.item.id.clone();
        let on_select = self.on_select.clone();
        ctx.on_event(move |event| {
            if is_current {
                return EventPropagation::Continue;
            }
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                if let Some(cb) = &on_select {
                    cb(id.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.item.label.clone()).with_style(
                Style {
                    color: Some(if self.is_current {
                        tokens.text_title
                    } else {
                        tokens.accent_primary
                    }),
                    font_size: Some(13.0),
                    font_weight: self.is_current.then_some(FontWeight::SemiBold),
                    ..Style::empty()
                },
            )])
            .with_style(Style {
                padding: Some(Insets::new(2.0, 4.0, 2.0, 4.0)),
                corner_radius: Some(4.0),
                cursor: Some(if self.is_current {
                    CursorShape::Default
                } else {
                    CursorShape::Pointer
                }),
                ..Style::default()
            });

        if let Some(key) = &self.semantic_key {
            let role = if self.is_current {
                SemanticRole::Text
            } else {
                SemanticRole::Link
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), role)
                    .with_label(self.item.label.clone())
                    .with_state(SemanticState {
                        selected: self.is_current,
                        ..SemanticState::default()
                    }),
            );
        }
        node
    }
}

impl Component for Breadcrumb {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let last_idx = self.items.len().saturating_sub(1);
        let mut children = Vec::with_capacity(self.items.len() * 2);

        for (idx, item) in self.items.iter().enumerate() {
            if idx > 0 {
                children.push(WidgetNode::text(self.separator.clone()).with_style(Style {
                    color: Some(tokens.text_muted),
                    font_size: Some(13.0),
                    ..Style::empty()
                }));
            }
            let item_key = self
                .semantic_key
                .as_ref()
                .and_then(|b| SemanticKey::new(format!("{}/item-{idx}", b.as_str())).ok());
            children.push(WidgetNode::keyed_component(
                format!("crumb-{}", item.id),
                BreadcrumbLink {
                    item: item.clone(),
                    is_current: idx == last_idx,
                    on_select: self.on_select.clone(),
                    semantic_key: item_key,
                },
            ));
        }

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 4.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Nav).with_label("Breadcrumb"),
            );
        }
        node
    }
}
