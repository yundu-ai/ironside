use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticNode, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};

use super::media_widgets::{map_audio_or_track_node, map_vector_graphic_node, map_video_node};
use super::widgets::{SemanticActionButton, SemanticCheckbox, SemanticTextInput};
use super::{
    BG_PANEL, BORDER_NORMAL, FG_MUTED, FG_PRIMARY, FG_TITLE, FG_WARN, SemanticViewContext,
};

pub(super) fn map_semantic_node(node: &SemanticNode, ctx: &SemanticViewContext) -> WidgetNode {
    let widget = if let Some(override_fn) = ctx.override_for(&node.key) {
        override_fn(node, ctx)
    } else {
        map_default_semantic_node(node, ctx)
    };
    widget.with_semantic_key(node.key.clone())
}

fn map_default_semantic_node(node: &SemanticNode, ctx: &SemanticViewContext) -> WidgetNode {
    let snap = ctx.snapshot();
    let m = ctx.metrics();
    let render_children = || -> Vec<WidgetNode> {
        node.children
            .iter()
            .filter_map(|id| snap.semantic_tree.get(*id))
            .map(|child| map_semantic_node(child, ctx))
            .collect()
    };

    match node.role {
        SemanticRole::Document
        | SemanticRole::Main
        | SemanticRole::Region
        | SemanticRole::Section
        | SemanticRole::Form
        | SemanticRole::Article => {
            let children = render_children();
            WidgetNode::container(children).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: m.gap,
                })),
                flex_grow: if node.role == SemanticRole::Document {
                    Some(1.0)
                } else {
                    None
                },
                ..Style::empty()
            })
        }
        SemanticRole::Header
        | SemanticRole::Footer
        | SemanticRole::Nav
        | SemanticRole::TabList
        | SemanticRole::Row => {
            let children = render_children();
            WidgetNode::container(children).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::SpaceBetween,
                    cross_align: FlexAlign::Center,
                    gap: m.gap,
                })),
                height: Some(m.row_height),
                ..Style::empty()
            })
        }
        SemanticRole::List
        | SemanticRole::DescriptionList
        | SemanticRole::Table
        | SemanticRole::Tree
        | SemanticRole::Grid => {
            let mut children = render_children();
            if children.is_empty() {
                children.push(WidgetNode::text("(空)").with_style(Style {
                    color: Some(FG_MUTED),
                    font_size: Some(m.font_size),
                    ..Style::empty()
                }));
            }
            WidgetNode::container(children).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: if m.corner_radius > 0.0 { 4.0 } else { 0.0 },
                })),
                flex_grow: Some(1.0),
                min_height: Some(m.input_height),
                padding: Some(Insets::all(m.padding)),
                overflow: Some(Overflow::Clip),
                background_color: Some(BG_PANEL),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: BORDER_NORMAL,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
        }
        SemanticRole::ListItem | SemanticRole::TreeItem => {
            let children = render_children();
            if children.is_empty() {
                let text = format_node_text(node);
                WidgetNode::text(text).with_style(Style {
                    color: Some(FG_PRIMARY),
                    font_size: Some(m.font_size),
                    height: Some(m.row_height),
                    ..Style::empty()
                })
            } else {
                WidgetNode::container(children).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::SpaceBetween,
                        cross_align: FlexAlign::Center,
                        gap: m.gap,
                    })),
                    height: Some(m.row_height),
                    ..Style::empty()
                })
            }
        }
        SemanticRole::Heading => {
            let text = format_node_text(node);
            WidgetNode::text(text).with_style(Style {
                color: Some(FG_TITLE),
                font_size: Some(m.title_font_size),
                height: Some(m.row_height),
                ..Style::empty()
            })
        }
        SemanticRole::Status | SemanticRole::Alert => {
            let text = format_node_text(node);
            WidgetNode::text(text).with_style(Style {
                color: Some(FG_WARN),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            })
        }
        SemanticRole::Button
        | SemanticRole::Tab
        | SemanticRole::MenuItem
        | SemanticRole::Select
        | SemanticRole::Slider
        | SemanticRole::SpinButton => WidgetNode::keyed_component(
            node.key.to_string(),
            SemanticActionButton {
                node: node.clone(),
                view_ctx: ctx.clone(),
            },
        ),
        SemanticRole::Checkbox | SemanticRole::Switch | SemanticRole::Radio => {
            WidgetNode::keyed_component(
                node.key.to_string(),
                SemanticCheckbox {
                    node: node.clone(),
                    view_ctx: ctx.clone(),
                },
            )
        }
        SemanticRole::TextInput | SemanticRole::TextArea => WidgetNode::keyed_component(
            node.key.to_string(),
            SemanticTextInput {
                node: node.clone(),
                view_ctx: ctx.clone(),
            },
        ),
        SemanticRole::VectorGraphic => map_vector_graphic_node(node, ctx),
        SemanticRole::Video => map_video_node(node, ctx, render_children()),
        SemanticRole::Audio | SemanticRole::MediaTrack => {
            map_audio_or_track_node(node, ctx, render_children())
        }
        _ => {
            let text = node
                .fallback_summary()
                .unwrap_or_else(|| format_node_text(node));
            let children = render_children();
            if children.is_empty() {
                WidgetNode::text(text).with_style(Style {
                    color: Some(FG_PRIMARY),
                    font_size: Some(m.font_size),
                    ..Style::empty()
                })
            } else {
                let mut all = Vec::with_capacity(children.len() + 1);
                if !text.is_empty() {
                    all.push(WidgetNode::text(text).with_style(Style {
                        color: Some(FG_PRIMARY),
                        font_size: Some(m.font_size),
                        ..Style::empty()
                    }));
                }
                all.extend(children);
                WidgetNode::container(all).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Column,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: m.gap,
                    })),
                    ..Style::empty()
                })
            }
        }
    }
}

fn format_node_text(node: &SemanticNode) -> String {
    match (&node.label, &node.value) {
        (Some(label), Some(value)) if !value.is_empty() => format!("{label}: {value}"),
        (Some(label), _) => label.clone(),
        (None, Some(value)) => value.clone(),
        (None, None) => String::new(),
    }
}
