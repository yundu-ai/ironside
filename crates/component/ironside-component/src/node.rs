use std::fmt;

use ironside_style::Style;

use crate::component::Component;

/// Declarative node returned by `Component::build`.
///
/// `WidgetNode` does not carry a `WidgetId`; IDs are allocated by `Runtime`.
pub enum WidgetNode {
    /// Empty node.
    Empty,
    /// Text leaf node.
    Text { text: String, style: Option<Style> },
    /// Container node holding child nodes.
    Container {
        children: Vec<WidgetNode>,
        style: Option<Style>,
    },
    /// Keyed placeholder node.
    Placeholder { key: String, style: Option<Style> },
    /// Embedded child component to be instantiated by `Runtime`.
    Component {
        component: Box<dyn Component>,
        key: Option<String>,
        style: Option<Style>,
    },
}

impl WidgetNode {
    /// Creates an empty node.
    pub fn empty() -> Self {
        Self::Empty
    }

    /// Creates a text node.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            style: None,
        }
    }

    /// Creates a container node with the given children.
    pub fn container(children: Vec<WidgetNode>) -> Self {
        Self::Container {
            children,
            style: None,
        }
    }

    /// Creates a keyed placeholder node.
    pub fn placeholder(key: impl Into<String>) -> Self {
        Self::Placeholder {
            key: key.into(),
            style: None,
        }
    }

    /// Wraps a child component to be instantiated by `Runtime`.
    pub fn component<C: Component>(component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: None,
            style: None,
        }
    }

    /// Wraps a keyed child component to be instantiated by `Runtime`.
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
            Self::Component { key, style, .. } => f
                .debug_struct("Component")
                .field("key", key)
                .field("style", style)
                .finish_non_exhaustive(),
        }
    }
}
