use ironside_style::Style;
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
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    id: WidgetId,
    parent: Option<WidgetId>,
    kind: WidgetKind,
    children: Vec<WidgetId>,
    style: Option<Style>,
}

impl Widget {
    /// Creates a new instantiated `Widget` without style.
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
            style: None,
        }
    }

    /// Sets the optional `Style` attached to this widget.
    pub fn with_style(mut self, style: Option<Style>) -> Self {
        self.style = style;
        self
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

    /// Returns the optional `Style` attached to this widget.
    pub fn style(&self) -> Option<&Style> {
        self.style.as_ref()
    }
}
