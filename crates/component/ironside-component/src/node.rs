use std::fmt;

use crate::component::Component;

/// Declarative node returned by `Component::build`.
///
/// `WidgetNode` does not carry a `WidgetId`; IDs are allocated by `Runtime`.
pub enum WidgetNode {
    /// Empty node.
    Empty,
    /// Text leaf node.
    Text { text: String },
    /// Container node holding child nodes.
    Container { children: Vec<WidgetNode> },
    /// Keyed placeholder node.
    Placeholder { key: String },
    /// Embedded child component to be instantiated by `Runtime`.
    Component {
        component: Box<dyn Component>,
        key: Option<String>,
    },
}

impl WidgetNode {
    /// Creates an empty node.
    pub fn empty() -> Self {
        Self::Empty
    }

    /// Creates a text node.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    /// Creates a container node with the given children.
    pub fn container(children: Vec<WidgetNode>) -> Self {
        Self::Container { children }
    }

    /// Creates a keyed placeholder node.
    pub fn placeholder(key: impl Into<String>) -> Self {
        Self::Placeholder { key: key.into() }
    }

    /// Wraps a child component to be instantiated by `Runtime`.
    pub fn component<C: Component>(component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: None,
        }
    }

    /// Wraps a keyed child component to be instantiated by `Runtime`.
    pub fn keyed_component<C: Component>(key: impl Into<String>, component: C) -> Self {
        Self::Component {
            component: Box::new(component),
            key: Some(key.into()),
        }
    }
}

impl fmt::Debug for WidgetNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Text { text } => f.debug_struct("Text").field("text", text).finish(),
            Self::Container { children } => f
                .debug_struct("Container")
                .field("children", children)
                .finish(),
            Self::Placeholder { key } => f.debug_struct("Placeholder").field("key", key).finish(),
            Self::Component { key, .. } => f
                .debug_struct("Component")
                .field("key", key)
                .finish_non_exhaustive(),
        }
    }
}
