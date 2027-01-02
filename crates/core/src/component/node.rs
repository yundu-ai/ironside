use std::fmt;
use std::sync::Arc;

use crate::rich_text::TextSpan;
use crate::scene::ImageId;
use crate::semantic::{SemanticKey, VectorGraphicData};
use crate::style::Style;

use super::overlay::OverlaySpec;
use super::semantics::WidgetSemantics;
use super::traits::Component;

/// Declarative node returned by `Component::build`.
///
/// `WidgetNode` does not carry a `WidgetId`; IDs are allocated by `Runtime`.
pub enum WidgetNode {
    Empty,
    Text {
        text: String,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    RichText {
        spans: Vec<TextSpan>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    Container {
        children: Vec<WidgetNode>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    Placeholder {
        key: String,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    Image {
        image_id: ImageId,
        alt_text: Option<String>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    VectorGraphic {
        data: Arc<VectorGraphicData>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    Component {
        component: Box<dyn Component>,
        key: Option<String>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
    /// Declarative overlay node lifted out of normal layout flow into the runtime overlay stack.
    Overlay {
        spec: OverlaySpec,
        child: Box<WidgetNode>,
        style: Option<Style>,
        semantics: Option<Box<WidgetSemantics>>,
        semantic_key: Option<SemanticKey>,
    },
}

impl WidgetNode {
    pub fn empty() -> Self {
        Self::Empty
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn rich_text(spans: Vec<TextSpan>) -> Self {
        Self::RichText {
            spans,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn container(children: Vec<WidgetNode>) -> Self {
        Self::Container {
            children,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn placeholder(key: impl Into<String>) -> Self {
        Self::Placeholder {
            key: key.into(),
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn image(image_id: ImageId) -> Self {
        Self::Image {
            image_id,
            alt_text: None,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn image_with_alt(image_id: ImageId, alt_text: impl Into<String>) -> Self {
        Self::Image {
            image_id,
            alt_text: Some(alt_text.into()),
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn vector_graphic(data: Arc<VectorGraphicData>) -> Self {
        Self::VectorGraphic {
            data,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn component<C: Component>(component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: None,
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn keyed_component<C: Component>(key: impl Into<String>, component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: Some(key.into()),
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    pub fn overlay(spec: OverlaySpec, child: WidgetNode) -> Self {
        Self::Overlay {
            spec,
            child: Box::new(child),
            style: None,
            semantics: None,
            semantic_key: None,
        }
    }

    /// Attaches a `Style` to this node (no-op for `WidgetNode::Empty`).
    pub fn with_style(mut self, style: Style) -> Self {
        match &mut self {
            Self::Empty => {}
            Self::Text { style: slot, .. }
            | Self::RichText { style: slot, .. }
            | Self::Container { style: slot, .. }
            | Self::Placeholder { style: slot, .. }
            | Self::Image { style: slot, .. }
            | Self::VectorGraphic { style: slot, .. }
            | Self::Component { style: slot, .. }
            | Self::Overlay { style: slot, .. } => {
                *slot = Some(style);
            }
        }
        self
    }

    /// Merges `patch` on top of any existing inline [`Style`] attached to this node (used by fluent
    /// chainable modifiers such as `.surface().p(16.0).gap(12.0)` so earlier fields are preserved).
    pub fn merge_style(mut self, patch: Style) -> Self {
        match &mut self {
            Self::Empty => {}
            Self::Text { style: slot, .. }
            | Self::RichText { style: slot, .. }
            | Self::Container { style: slot, .. }
            | Self::Placeholder { style: slot, .. }
            | Self::Image { style: slot, .. }
            | Self::VectorGraphic { style: slot, .. }
            | Self::Component { style: slot, .. }
            | Self::Overlay { style: slot, .. } => {
                *slot = Some(match slot.take() {
                    Some(existing) => existing.merge(&patch),
                    None => patch,
                });
            }
        }
        self
    }

    /// Returns a reference to the inline [`Style`] attached to this node, if any.
    pub fn style_ref(&self) -> Option<&Style> {
        match self {
            Self::Empty => None,
            Self::Text { style, .. }
            | Self::RichText { style, .. }
            | Self::Container { style, .. }
            | Self::Placeholder { style, .. }
            | Self::Image { style, .. }
            | Self::VectorGraphic { style, .. }
            | Self::Component { style, .. }
            | Self::Overlay { style, .. } => style.as_ref(),
        }
    }

    /// Attaches semantic metadata for `SemanticTree` projection (no-op for `WidgetNode::Empty`).
    pub fn semantics(mut self, semantics: WidgetSemantics) -> Self {
        match &mut self {
            Self::Empty => {}
            Self::Text {
                semantics: slot, ..
            }
            | Self::RichText {
                semantics: slot, ..
            }
            | Self::Container {
                semantics: slot, ..
            }
            | Self::Placeholder {
                semantics: slot, ..
            }
            | Self::Image {
                semantics: slot, ..
            }
            | Self::VectorGraphic {
                semantics: slot, ..
            }
            | Self::Component {
                semantics: slot, ..
            }
            | Self::Overlay {
                semantics: slot, ..
            } => {
                *slot = Some(Box::new(semantics));
            }
        }
        self
    }

    /// Attaches a `SemanticKey` binding for platform accessibility geometry projection.
    pub fn with_semantic_key(mut self, key: SemanticKey) -> Self {
        match &mut self {
            Self::Empty => {}
            Self::Text {
                semantic_key: slot, ..
            }
            | Self::RichText {
                semantic_key: slot, ..
            }
            | Self::Container {
                semantic_key: slot, ..
            }
            | Self::Placeholder {
                semantic_key: slot, ..
            }
            | Self::Image {
                semantic_key: slot, ..
            }
            | Self::VectorGraphic {
                semantic_key: slot, ..
            }
            | Self::Component {
                semantic_key: slot, ..
            }
            | Self::Overlay {
                semantic_key: slot, ..
            } => {
                *slot = Some(key);
            }
        }
        self
    }
}

impl fmt::Debug for WidgetNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Text {
                text,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("Text")
                .field("text", text)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::RichText {
                spans,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("RichText")
                .field("spans", spans)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::Container {
                children,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("Container")
                .field("children", children)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::Placeholder {
                key,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("Placeholder")
                .field("key", key)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::Image {
                image_id,
                alt_text,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("Image")
                .field("image_id", image_id)
                .field("alt_text", alt_text)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::VectorGraphic {
                data,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("VectorGraphic")
                .field("title", &data.title)
                .field("primitives", &data.primitives.len())
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::Component {
                key,
                style,
                semantics,
                semantic_key,
                ..
            } => f
                .debug_struct("Component")
                .field("key", key)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
            Self::Overlay {
                spec,
                child,
                style,
                semantics,
                semantic_key,
            } => f
                .debug_struct("Overlay")
                .field("spec", spec)
                .field("child", child)
                .field("style", style)
                .field("semantics", semantics)
                .field("semantic_key", semantic_key)
                .finish(),
        }
    }
}
