//! Semantic key, accessibility label, and reconciliation ID mutation helpers on [`WidgetNode`].

use ironside_core::component::{WidgetNode, WidgetSemantics};
use ironside_core::semantic::{SemanticKey, SemanticRole};

pub(super) fn apply_semantic_key(mut node: WidgetNode, key: SemanticKey) -> WidgetNode {
    match &mut node {
        WidgetNode::Empty => {}
        WidgetNode::Text {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::RichText {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Container {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Placeholder {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Image {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::VectorGraphic {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Component {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Overlay {
            semantics,
            semantic_key,
            ..
        } => {
            *semantic_key = Some(key.clone());
            if let Some(sem) = semantics {
                sem.key = key;
            }
        }
    }
    node
}

pub(super) fn apply_a11y_label(mut node: WidgetNode, label: String) -> WidgetNode {
    let default_role = match &node {
        WidgetNode::Text { .. } | WidgetNode::RichText { .. } => SemanticRole::Text,
        WidgetNode::Image { .. } => SemanticRole::Image,
        WidgetNode::VectorGraphic { .. } => SemanticRole::VectorGraphic,
        _ => SemanticRole::Region,
    };
    match &mut node {
        WidgetNode::Empty => {}
        WidgetNode::Text {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::RichText {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Container {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Placeholder {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Image {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::VectorGraphic {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Component {
            semantics,
            semantic_key,
            ..
        }
        | WidgetNode::Overlay {
            semantics,
            semantic_key,
            ..
        } => {
            if let Some(sem) = semantics {
                sem.label = Some(label);
            } else {
                let key = semantic_key
                    .clone()
                    .unwrap_or_else(|| SemanticKey::new("a11y/node").expect("valid static key"));
                *semantics = Some(Box::new(
                    WidgetSemantics::new(key, default_role).with_label(label),
                ));
            }
        }
    }
    node
}

pub(super) fn apply_id(mut node: WidgetNode, id: String) -> WidgetNode {
    let parsed_key = SemanticKey::new(&id).ok();
    match &mut node {
        WidgetNode::Empty => {}
        WidgetNode::Component {
            key, semantic_key, ..
        } => {
            *key = Some(id);
            if semantic_key.is_none() {
                *semantic_key = parsed_key;
            }
        }
        WidgetNode::Text { semantic_key, .. }
        | WidgetNode::RichText { semantic_key, .. }
        | WidgetNode::Container { semantic_key, .. }
        | WidgetNode::Placeholder { semantic_key, .. }
        | WidgetNode::Image { semantic_key, .. }
        | WidgetNode::VectorGraphic { semantic_key, .. }
        | WidgetNode::Overlay { semantic_key, .. } => {
            if let Some(sk) = parsed_key {
                *semantic_key = Some(sk);
            }
        }
    }
    node
}
