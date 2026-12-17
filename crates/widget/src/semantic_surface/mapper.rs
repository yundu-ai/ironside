use ironside_core::component::{OverlaySpec, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticNode, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, GridLayout, GridTrack, LayoutMode,
    Overflow, Style,
};

use crate::controls::ProgressBar;
use crate::theme::current_theme_tokens;

use super::SemanticViewContext;
use super::media_widgets::{map_audio_or_track_node, map_vector_graphic_node, map_video_node};
use super::widgets::{SemanticActionButton, SemanticCheckbox, SemanticTextInput};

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
    let tokens = current_theme_tokens();
    let bg_panel = tokens.surface_panel;
    let border_normal = tokens.border_normal;
    let fg_muted = tokens.text_muted;
    let fg_primary = tokens.text_primary;
    let fg_title = tokens.text_title;
    let fg_warn = tokens.status_warning;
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
        | SemanticRole::Tree => {
            let mut children = render_children();
            if children.is_empty() {
                children.push(WidgetNode::text("(空)").with_style(Style {
                    color: Some(fg_muted),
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
                overflow: Some(Overflow::Auto),
                background_color: Some(bg_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
        }
        SemanticRole::Grid => {
            let children = render_children();
            WidgetNode::container(children).with_style(Style {
                layout: Some(LayoutMode::Grid(GridLayout {
                    columns: vec![GridTrack::Fr(1.0), GridTrack::Fr(1.0)],
                    row_gap: m.gap,
                    column_gap: m.gap,
                    ..GridLayout::default()
                })),
                padding: Some(Insets::all(m.padding)),
                background_color: Some(bg_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
        }
        SemanticRole::Progress | SemanticRole::Meter => {
            let fraction = parse_progress_fraction(node.value.as_deref());
            let mut bar = match fraction {
                Some(f) => ProgressBar::determinate(f),
                None => ProgressBar::indeterminate(0.35),
            }
            .role(node.role)
            .height(m.row_height.clamp(4.0, 12.0))
            .corner_radius(m.corner_radius);
            if let Some(label) = &node.label {
                bar = bar.label(label.clone());
            }
            WidgetNode::component(bar)
        }
        SemanticRole::Dialog | SemanticRole::AlertDialog => {
            let mut body = Vec::new();
            if let Some(title) = &node.label {
                body.push(WidgetNode::text(title.clone()).with_style(Style {
                    color: Some(fg_title),
                    font_size: Some(m.title_font_size),
                    ..Style::empty()
                }));
            }
            body.extend(render_children());
            let panel = WidgetNode::container(body).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: m.gap,
                })),
                padding: Some(Insets::all(m.padding.max(8.0))),
                background_color: Some(bg_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            });
            WidgetNode::overlay(OverlaySpec::modal(), panel)
        }
        SemanticRole::Popover | SemanticRole::Menu => {
            let mut body = Vec::new();
            if let Some(title) = &node.label {
                body.push(WidgetNode::text(title.clone()).with_style(Style {
                    color: Some(fg_title),
                    font_size: Some(m.font_size),
                    ..Style::empty()
                }));
            }
            body.extend(render_children());
            let panel = WidgetNode::container(body).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: m.gap,
                })),
                padding: Some(Insets::all(m.padding.max(4.0))),
                background_color: Some(bg_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            });
            WidgetNode::overlay(OverlaySpec::popover(), panel)
        }
        SemanticRole::Tooltip => {
            let text = format_node_text(node);
            let tip = WidgetNode::container(vec![WidgetNode::text(text).with_style(Style {
                color: Some(fg_primary),
                font_size: Some(m.font_size),
                ..Style::empty()
            })])
            .with_style(Style {
                padding: Some(Insets::all(m.padding.max(4.0))),
                background_color: Some(bg_panel),
                corner_radius: Some(m.corner_radius),
                border: Some(Border {
                    width: 1.0,
                    color: border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            });
            WidgetNode::overlay(OverlaySpec::tooltip(), tip)
        }
        SemanticRole::ListItem | SemanticRole::TreeItem => {
            let children = render_children();
            if children.is_empty() {
                let text = format_node_text(node);
                WidgetNode::text(text).with_style(Style {
                    color: Some(fg_primary),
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
                color: Some(fg_title),
                font_size: Some(m.title_font_size),
                height: Some(m.row_height),
                ..Style::empty()
            })
        }
        SemanticRole::Status | SemanticRole::Alert => {
            let text = format_node_text(node);
            WidgetNode::text(text).with_style(Style {
                color: Some(fg_warn),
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
                    color: Some(fg_primary),
                    font_size: Some(m.font_size),
                    ..Style::empty()
                })
            } else {
                let mut all = Vec::with_capacity(children.len() + 1);
                if !text.is_empty() {
                    all.push(WidgetNode::text(text).with_style(Style {
                        color: Some(fg_primary),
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

fn parse_progress_fraction(raw: Option<&str>) -> Option<f32> {
    let s = raw?.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v: f32 = pct.trim().parse().ok()?;
        Some((v / 100.0).clamp(0.0, 1.0))
    } else {
        let v: f32 = s.parse().ok()?;
        if v > 1.0 {
            Some((v / 100.0).clamp(0.0, 1.0))
        } else {
            Some(v.clamp(0.0, 1.0))
        }
    }
}
