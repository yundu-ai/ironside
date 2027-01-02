//! Tabbed navigation controls (`TabList` / `Tab` / `TabPanel`) (issue 23).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type TabContentBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;
type TabChangeCallback = Rc<dyn Fn(String)>;

/// Single tab definition inside [`Tabs`].
#[derive(Clone)]
pub struct TabItem {
    pub id: String,
    pub label: String,
    content: TabContentBuilder,
}

impl TabItem {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        content: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            content: Rc::new(content),
        }
    }
}

/// Tabbed container mapping to `SemanticRole::TabList`, `Tab`, and `TabPanel`.
pub struct Tabs {
    items: Vec<TabItem>,
    active: Signal<String>,
    on_change: Option<TabChangeCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Tabs {
    pub fn new(items: Vec<TabItem>, active: Signal<String>) -> Self {
        Self {
            items,
            active,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn on_change(mut self, f: impl Fn(String) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct TabButton {
    id: String,
    label: String,
    is_active: bool,
    active: Signal<String>,
    on_change: Option<TabChangeCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for TabButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let id = self.id.clone();
        let active = self.active;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter | Key::Space)
                        || matches!(&k.key, Key::Character(c) if c == " ")
                }
                _ => false,
            };
            if activated {
                active.set(id.clone());
                if let Some(cb) = &on_change {
                    cb(id.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
                Style {
                    color: Some(if self.is_active {
                        tokens.text_on_accent
                    } else {
                        tokens.text_primary
                    }),
                    ..Style::empty()
                },
            )])
            .with_style(Style {
                padding_logical: Some(ironside_core::geometry::LogicalInsets::new(
                    Some(6.0),
                    Some(12.0),
                    Some(6.0),
                    Some(12.0),
                )),
                background_color: Some(if self.is_active {
                    tokens.accent_primary
                } else {
                    tokens.surface_control
                }),
                corner_radius: Some(4.0),
                cursor: Some(CursorShape::Pointer),
                ..Style::default()
            });
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                selected: self.is_active,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Tab)
                    .with_label(self.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}

impl Component for Tabs {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let ids: Vec<String> = self.items.iter().map(|i| i.id.clone()).collect();
        let active_sig = self.active;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            let Event::Keyboard(k) = event else {
                return EventPropagation::Continue;
            };
            if ids.is_empty() {
                return EventPropagation::Continue;
            }
            let cur = active_sig.get();
            let cur_idx = ids.iter().position(|id| id == &cur).unwrap_or(0);
            let next_idx = match k.key {
                Key::ArrowRight => (cur_idx + 1) % ids.len(),
                Key::ArrowLeft => {
                    if cur_idx == 0 {
                        ids.len() - 1
                    } else {
                        cur_idx - 1
                    }
                }
                Key::Home => 0,
                Key::End => ids.len() - 1,
                _ => return EventPropagation::Continue,
            };
            let next_id = ids[next_idx].clone();
            active_sig.set(next_id.clone());
            if let Some(cb) = &on_change {
                cb(next_id);
            }
            EventPropagation::Stop
        });

        let tokens = current_theme_tokens();
        let active_id = self.active.get();
        let mut tab_buttons = Vec::with_capacity(self.items.len());
        let mut active_item: Option<&TabItem> = None;

        for (idx, item) in self.items.iter().enumerate() {
            let is_active =
                item.id == active_id || (active_item.is_none() && idx == 0 && active_id.is_empty());
            if is_active {
                active_item = Some(item);
            }
            let tab_key = self
                .semantic_key
                .as_ref()
                .and_then(|base| SemanticKey::new(format!("{}/tab-{idx}", base.as_str())).ok());
            tab_buttons.push(WidgetNode::keyed_component(
                format!("tab-{}", item.id),
                TabButton {
                    id: item.id.clone(),
                    label: item.label.clone(),
                    is_active,
                    active: self.active,
                    on_change: self.on_change.clone(),
                    semantic_key: tab_key,
                },
            ));
        }

        let mut tab_list = WidgetNode::container(tab_buttons).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 4.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            tab_list = tab_list.semantics(WidgetSemantics::new(key.clone(), SemanticRole::TabList));
        }

        let panel_body = active_item
            .or_else(|| self.items.first())
            .map(|item| (item.content)(ctx))
            .unwrap_or_else(WidgetNode::empty);

        let mut panel = WidgetNode::container(vec![panel_body]).with_style(Style {
            padding: Some(Insets::all(8.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            ..Style::default()
        });
        if let Some(base) = &self.semantic_key
            && let Ok(panel_key) = SemanticKey::new(format!("{}/panel", base.as_str()))
        {
            panel = panel.semantics(WidgetSemantics::new(panel_key, SemanticRole::TabPanel));
        }

        WidgetNode::container(vec![tab_list, panel]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 6.0,
            })),
            ..Style::default()
        })
    }
}
