use std::fmt;

use ironside_types::WidgetId;

use crate::event::{Event, EventHandler, EventPropagation};

/// Context provided by `Runtime` during `Component::build`.
pub struct BuildContext {
    widget_id: WidgetId,
    event_handlers: Vec<EventHandler>,
    focusable: bool,
}

impl BuildContext {
    /// Creates a new `BuildContext` for the widget being built.
    pub fn new(widget_id: WidgetId) -> Self {
        Self {
            widget_id,
            event_handlers: Vec::new(),
            focusable: false,
        }
    }

    /// Returns the `WidgetId` assigned to the widget currently being built.
    pub fn widget_id(&self) -> WidgetId {
        self.widget_id
    }

    /// Registers an event handler on the widget currently being built.
    pub fn on_event(&mut self, handler: impl Fn(&Event) -> EventPropagation + 'static) {
        self.event_handlers.push(Box::new(handler));
    }

    /// Marks whether the widget currently being built can receive focus.
    pub fn set_focusable(&mut self, focusable: bool) {
        self.focusable = focusable;
    }

    /// Returns whether the widget currently being built is marked focusable.
    pub fn is_focusable(&self) -> bool {
        self.focusable
    }

    /// Consumes the context and returns all event handlers registered during this build.
    pub fn into_event_handlers(self) -> Vec<EventHandler> {
        self.event_handlers
    }

    /// Consumes the context and returns `(event_handlers, focusable)`.
    pub fn into_parts(self) -> (Vec<EventHandler>, bool) {
        (self.event_handlers, self.focusable)
    }
}

impl fmt::Debug for BuildContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BuildContext")
            .field("widget_id", &self.widget_id)
            .field("event_handler_count", &self.event_handlers.len())
            .field("focusable", &self.focusable)
            .finish()
    }
}
