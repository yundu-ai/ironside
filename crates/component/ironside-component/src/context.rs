use ironside_types::WidgetId;

/// Context provided by `Runtime` during `Component::build`.
#[derive(Debug)]
pub struct BuildContext {
    widget_id: WidgetId,
}

impl BuildContext {
    /// Creates a new `BuildContext` for the widget being built.
    pub fn new(widget_id: WidgetId) -> Self {
        Self { widget_id }
    }

    /// Returns the `WidgetId` assigned to the widget currently being built.
    pub fn widget_id(&self) -> WidgetId {
        self.widget_id
    }
}
