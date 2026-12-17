use ironside_core::component::WidgetNode;
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind};

use super::OuterMeta;

pub(super) fn merge_styles(base: Option<Style>, override_style: Option<Style>) -> Option<Style> {
    match (base, override_style) {
        (Some(base), Some(override_style)) => Some(base.merge(&override_style)),
        (Some(base), None) => Some(base),
        (None, Some(override_style)) => Some(override_style),
        (None, None) => None,
    }
}

pub(super) fn build_leaf_widget(
    id: WidgetId,
    parent: Option<WidgetId>,
    node: WidgetNode,
    outer: OuterMeta,
) -> Widget {
    match node {
        WidgetNode::Empty => Widget::new(id, parent, WidgetKind::Empty, Vec::new())
            .with_semantic_key(outer.semantic_key),
        WidgetNode::Text {
            text,
            style,
            semantics,
            semantic_key,
        } => {
            let (merged_style, merged_key) = outer.merge(style, semantic_key);
            Widget::new(id, parent, WidgetKind::Text(text), Vec::new())
                .with_style(merged_style)
                .with_semantics(semantics)
                .with_semantic_key(merged_key)
        }
        WidgetNode::RichText {
            spans,
            style,
            semantics,
            semantic_key,
        } => {
            let (merged_style, merged_key) = outer.merge(style, semantic_key);
            Widget::new(id, parent, WidgetKind::RichText(spans), Vec::new())
                .with_style(merged_style)
                .with_semantics(semantics)
                .with_semantic_key(merged_key)
        }
        WidgetNode::Placeholder {
            key,
            style,
            semantics,
            semantic_key,
        } => {
            let (merged_style, merged_key) = outer.merge(style, semantic_key);
            Widget::new(id, parent, WidgetKind::Placeholder { key }, Vec::new())
                .with_style(merged_style)
                .with_semantics(semantics)
                .with_semantic_key(merged_key)
        }
        WidgetNode::Image {
            image_id,
            alt_text,
            style,
            semantics,
            semantic_key,
        } => {
            let (merged_style, merged_key) = outer.merge(style, semantic_key);
            Widget::new(
                id,
                parent,
                WidgetKind::Image { image_id, alt_text },
                Vec::new(),
            )
            .with_style(merged_style)
            .with_semantics(semantics)
            .with_semantic_key(merged_key)
        }
        WidgetNode::VectorGraphic {
            data,
            style,
            semantics,
            semantic_key,
        } => {
            let (merged_style, merged_key) = outer.merge(style, semantic_key);
            Widget::new(id, parent, WidgetKind::VectorGraphic(data), Vec::new())
                .with_style(merged_style)
                .with_semantics(semantics)
                .with_semantic_key(merged_key)
        }
        WidgetNode::Container { .. }
        | WidgetNode::Overlay { .. }
        | WidgetNode::Component { .. } => {
            unreachable!("Container, Overlay, and Component are handled by caller")
        }
    }
}

pub(super) fn inline_kind_matches(old_kind: &WidgetKind, new_node: &WidgetNode) -> bool {
    matches!(
        (old_kind, new_node),
        (WidgetKind::Empty, WidgetNode::Empty)
            | (WidgetKind::Text(_), WidgetNode::Text { .. })
            | (WidgetKind::RichText(_), WidgetNode::RichText { .. })
            | (WidgetKind::Image { .. }, WidgetNode::Image { .. })
            | (
                WidgetKind::VectorGraphic(_),
                WidgetNode::VectorGraphic { .. }
            )
            | (WidgetKind::Container, WidgetNode::Container { .. })
            | (WidgetKind::Overlay(_), WidgetNode::Overlay { .. })
    )
}
