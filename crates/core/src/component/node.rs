use std::fmt;
use std::sync::Arc;

use crate::scene::ImageId;
use crate::semantic::VectorGraphicData;
use crate::style::Style;

use super::component::Component;

/// Declarative node returned by `Component::build`.
///
/// `WidgetNode` does not carry a `WidgetId`; IDs are allocated by `Runtime`.
pub enum WidgetNode {
    Empty,
    Text {
        text: String,
        style: Option<Style>,
    },
    Container {
        children: Vec<WidgetNode>,
        style: Option<Style>,
    },
    Placeholder {
        key: String,
        style: Option<Style>,
    },
    Image {
        image_id: ImageId,
        alt_text: Option<String>,
        style: Option<Style>,
    },
    VectorGraphic {
        data: Arc<VectorGraphicData>,
        style: Option<Style>,
    },
    Component {
        component: Box<dyn Component>,
        key: Option<String>,
        style: Option<Style>,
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
        }
    }

    pub fn container(children: Vec<WidgetNode>) -> Self {
        Self::Container {
            children,
            style: None,
        }
    }

    pub fn placeholder(key: impl Into<String>) -> Self {
        Self::Placeholder {
            key: key.into(),
            style: None,
        }
    }

    pub fn image(image_id: ImageId) -> Self {
        Self::Image {
            image_id,
            alt_text: None,
            style: None,
        }
    }

    pub fn image_with_alt(image_id: ImageId, alt_text: impl Into<String>) -> Self {
        Self::Image {
            image_id,
            alt_text: Some(alt_text.into()),
            style: None,
        }
    }

    pub fn vector_graphic(data: Arc<VectorGraphicData>) -> Self {
        Self::VectorGraphic { data, style: None }
    }

    pub fn component<C: Component>(component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: None,
            style: None,
        }
    }

    pub fn keyed_component<C: Component>(key: impl Into<String>, component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: Some(key.into()),
            style: None,
        }
    }

    /// Attaches a `Style` to this node (no-op for `WidgetNode::Empty`).
    pub fn with_style(mut self, style: Style) -> Self {
        match &mut self {
            Self::Empty => {}
            Self::Text { style: slot, .. }
            | Self::Container { style: slot, .. }
            | Self::Placeholder { style: slot, .. }
            | Self::Image { style: slot, .. }
            | Self::VectorGraphic { style: slot, .. }
            | Self::Component { style: slot, .. } => {
                *slot = Some(style);
            }
        }
        self
    }
}

impl fmt::Debug for WidgetNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Text { text, style } => f
                .debug_struct("Text")
                .field("text", text)
                .field("style", style)
                .finish(),
            Self::Container { children, style } => f
                .debug_struct("Container")
                .field("children", children)
                .field("style", style)
                .finish(),
            Self::Placeholder { key, style } => f
                .debug_struct("Placeholder")
                .field("key", key)
                .field("style", style)
                .finish(),
            Self::Image {
                image_id,
                alt_text,
                style,
            } => f
                .debug_struct("Image")
                .field("image_id", image_id)
                .field("alt_text", alt_text)
                .field("style", style)
                .finish(),
            Self::VectorGraphic { data, style } => f
                .debug_struct("VectorGraphic")
                .field("title", &data.title)
                .field("primitives", &data.primitives.len())
                .field("style", style)
                .finish(),
            Self::Component { key, style, .. } => f
                .debug_struct("Component")
                .field("key", key)
                .field("style", style)
                .finish_non_exhaustive(),
        }
    }
}
