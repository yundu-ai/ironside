//! Horizontal themed chrome strips: [`Toolbar`] and [`StatusBar`].

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{LiveRegionPoliteness, SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Style,
};

use crate::theme::current_theme_tokens;

type ItemsBuilder = Rc<dyn Fn(&mut BuildContext) -> Vec<WidgetNode>>;

/// Horizontal themed action strip with optional leading title.
pub struct Toolbar {
    title: Option<String>,
    items: ItemsBuilder,
    semantic_key: Option<SemanticKey>,
}

impl Toolbar {
    pub fn new(items: impl Fn(&mut BuildContext) -> Vec<WidgetNode> + 'static) -> Self {
        Self {
            title: None,
            items: Rc::new(items),
            semantic_key: None,
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Toolbar {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let mut children = Vec::new();
        if let Some(title) = &self.title {
            children.push(WidgetNode::text(title.clone()).with_style(Style {
                color: Some(tokens.text_title),
                font_size: Some(14.0),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }));
        }
        children.extend((self.items)(ctx));

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(tokens.surface_panel),
            border_sides: Some(BorderSides {
                bottom: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                ..BorderSides::default()
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let label = self.title.clone().unwrap_or_else(|| "Toolbar".into());
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Header).with_label(label),
            );
        }
        node
    }
}

/// Horizontal bottom status strip with left message/items and right-aligned status items.
#[derive(Default)]
pub struct StatusBar {
    message: Option<String>,
    left: Option<ItemsBuilder>,
    right: Option<ItemsBuilder>,
    semantic_key: Option<SemanticKey>,
}

impl StatusBar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    pub fn left(mut self, items: impl Fn(&mut BuildContext) -> Vec<WidgetNode> + 'static) -> Self {
        self.left = Some(Rc::new(items));
        self
    }

    pub fn right(mut self, items: impl Fn(&mut BuildContext) -> Vec<WidgetNode> + 'static) -> Self {
        self.right = Some(Rc::new(items));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for StatusBar {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();

        let mut left_children = Vec::new();
        if let Some(msg) = &self.message {
            left_children.push(WidgetNode::text(msg.clone()).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(12.0),
                ..Style::empty()
            }));
        }
        if let Some(builder) = &self.left {
            left_children.extend(builder(ctx));
        }
        let left_group = WidgetNode::container(left_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            ..Style::default()
        });

        let right_children = self
            .right
            .as_ref()
            .map(|builder| builder(ctx))
            .unwrap_or_default();
        let right_group = WidgetNode::container(right_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::End,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![left_group, right_group]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 12.0,
            })),
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            background_color: Some(tokens.surface_panel),
            border_sides: Some(BorderSides {
                top: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                ..BorderSides::default()
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let label = self.message.clone().unwrap_or_else(|| "Status Bar".into());
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Status)
                    .with_label(label)
                    .with_state(SemanticState {
                        live_region: LiveRegionPoliteness::Polite,
                        ..SemanticState::default()
                    }),
            );
        }
        node
    }
}
