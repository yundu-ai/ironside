use std::sync::Arc;

use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::semantic::{
    MediaMetadata, MediaRenderMode, SemanticNode, SemanticPayload, SemanticRole,
};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};

use super::super::{BG_PANEL, BORDER_NORMAL, FG_MUTED, FG_PRIMARY, FG_TITLE, SemanticViewContext};

pub(crate) fn map_vector_graphic_node(
    node: &SemanticNode,
    ctx: &SemanticViewContext,
) -> WidgetNode {
    let m = ctx.metrics();
    if let Some(SemanticPayload::VectorGraphic(data)) = &node.payload {
        if ctx.capabilities().vector_graphic == MediaRenderMode::GpuTexture {
            let [_, _, vb_w, vb_h] = data.view_box;
            let width = if vb_w.is_finite() && vb_w > 0.0 {
                vb_w.clamp(24.0, 480.0)
            } else {
                120.0
            };
            let height = if vb_h.is_finite() && vb_h > 0.0 {
                vb_h.clamp(24.0, 320.0)
            } else {
                80.0
            };
            return WidgetNode::vector_graphic(Arc::new(data.clone())).with_style(Style {
                width: Some(width),
                height: Some(height),
                ..Style::empty()
            });
        }

        let summary = node
            .fallback_summary()
            .unwrap_or_else(|| format!("[vector: {}]", data.title));
        let line = match &data.description {
            Some(desc) if !desc.is_empty() => format!("{summary} - {desc}"),
            _ => summary,
        };
        return WidgetNode::text(line).with_style(Style {
            color: Some(FG_PRIMARY),
            font_size: Some(m.font_size),
            height: Some(m.row_height),
            ..Style::empty()
        });
    }

    let text = node
        .fallback_summary()
        .or_else(|| node.label.clone())
        .unwrap_or_else(|| "[vector]".to_string());
    WidgetNode::text(text).with_style(Style {
        color: Some(FG_PRIMARY),
        font_size: Some(m.font_size),
        height: Some(m.row_height),
        ..Style::empty()
    })
}

pub(crate) fn map_video_node(
    node: &SemanticNode,
    ctx: &SemanticViewContext,
    children: Vec<WidgetNode>,
) -> WidgetNode {
    let m = ctx.metrics();
    let Some(SemanticPayload::Media(meta)) = &node.payload else {
        return fallback_media_container(node, None, "video", ctx, children);
    };

    if ctx.capabilities().video == MediaRenderMode::GpuTexture
        && let Some(textures) = ctx.media_textures()
        && let Some(image_id) = textures.lookup(&node.key)
    {
        let mut items = Vec::with_capacity(children.len() + 4);
        if let Some(title) = &node.label {
            items.push(WidgetNode::text(title.clone()).with_style(Style {
                color: Some(FG_TITLE),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            }));
        }
        items.push(WidgetNode::image(image_id).with_style(Style {
            width: Some(240.0),
            height: Some(120.0),
            ..Style::empty()
        }));
        if let Some(subtitle) = active_subtitle_line(meta) {
            items.push(WidgetNode::text(subtitle).with_style(Style {
                color: Some(FG_PRIMARY),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            }));
        }
        items.push(
            WidgetNode::text(meta.fallback_summary("video")).with_style(Style {
                color: Some(FG_MUTED),
                font_size: Some(m.font_size),
                height: Some(m.row_height),
                ..Style::empty()
            }),
        );
        items.extend(children);

        return WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: m.gap,
            })),
            padding: Some(Insets::all(m.padding)),
            background_color: Some(BG_PANEL),
            corner_radius: Some(m.corner_radius),
            border: Some(Border {
                width: 1.0,
                color: BORDER_NORMAL,
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        });
    }

    fallback_media_container(node, Some(meta), "video", ctx, children)
}

pub(crate) fn map_audio_or_track_node(
    node: &SemanticNode,
    ctx: &SemanticViewContext,
    children: Vec<WidgetNode>,
) -> WidgetNode {
    let kind = match node.role {
        SemanticRole::Audio => "audio",
        _ => "track",
    };
    let meta = match &node.payload {
        Some(SemanticPayload::Media(meta)) => Some(meta),
        _ => None,
    };
    fallback_media_container(node, meta, kind, ctx, children)
}

fn fallback_media_container(
    node: &SemanticNode,
    meta: Option<&MediaMetadata>,
    kind: &str,
    ctx: &SemanticViewContext,
    children: Vec<WidgetNode>,
) -> WidgetNode {
    let m = ctx.metrics();
    let header = match (&node.label, &node.description) {
        (Some(title), Some(desc)) if !desc.is_empty() => format!("{title} ({desc})"),
        (Some(title), _) => title.clone(),
        (None, Some(desc)) => desc.clone(),
        (None, None) => String::new(),
    };
    let summary = meta
        .map(|m| m.fallback_summary(kind))
        .or_else(|| node.fallback_summary())
        .unwrap_or_default();

    let combined = match (header.is_empty(), summary.is_empty()) {
        (false, false) => format!("{header} {summary}"),
        (false, true) => header,
        (true, false) => summary,
        (true, true) => format!("[{kind}]"),
    };

    if children.is_empty() {
        WidgetNode::text(combined).with_style(Style {
            color: Some(FG_PRIMARY),
            font_size: Some(m.font_size),
            height: Some(m.row_height),
            ..Style::empty()
        })
    } else {
        let mut items = Vec::with_capacity(children.len() + 1);
        items.push(WidgetNode::text(combined).with_style(Style {
            color: Some(FG_PRIMARY),
            font_size: Some(m.font_size),
            height: Some(m.row_height),
            ..Style::empty()
        }));
        items.extend(children);
        WidgetNode::container(items).with_style(Style {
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

fn active_subtitle_line(meta: &MediaMetadata) -> Option<String> {
    meta.tracks.iter().filter(|t| t.active).find_map(|track| {
        track
            .active_cue_at(meta.current_time_ms)
            .map(|cue| format!("[{}] {}", track.label, cue.text))
    })
}
