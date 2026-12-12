use ironside_types::WidgetId;

/// Semantic kind of an instantiated `Widget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetKind {
    /// Empty node.
    Empty,
    /// Text leaf node.
    Text(String),
    /// Container node holding children.
    Container,
    /// Keyed placeholder node.
    Placeholder { key: String },
    /// Component wrapper node whose child is a nested component widget.
    Component,
}

/// Instantiated semantic node stored in a `WidgetTree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    id: WidgetId,
    parent: Option<WidgetId>,
    kind: WidgetKind,
    children: Vec<WidgetId>,
}

impl Widget {
    /// Creates a new instantiated `Widget`.
    pub fn new(
        id: WidgetId,
        parent: Option<WidgetId>,
        kind: WidgetKind,
        children: Vec<WidgetId>,
    ) -> Self {
        Self {
            id,
            parent,
            kind,
            children,
        }
    }

    /// Returns this widget's unique ID.
    pub fn id(&self) -> WidgetId {
        self.id
    }

    /// Returns this widget's parent ID, or `None` if it is the root.
    pub fn parent(&self) -> Option<WidgetId> {
        self.parent
    }

    /// Returns this widget's semantic kind.
    pub fn kind(&self) -> &WidgetKind {
        &self.kind
    }

    /// Returns this widget's child widget IDs in declaration order.
    pub fn children(&self) -> &[WidgetId] {
        &self.children
    }
}
