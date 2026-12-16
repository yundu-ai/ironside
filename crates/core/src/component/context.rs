use std::fmt;

use crate::types::WidgetId;

use super::event::{Event, EventHandler, EventPropagation};

/// Context provided by `Runtime` during `Component::build`.
pub struct BuildContext {
    widget_id: WidgetId,
    event_handlers: Vec<EventHandler>,
    focusable: bool,
}

impl BuildContext {
    pub fn new(widget_id: WidgetId) -> Self {
        Self {
            widget_id,
            event_handlers: Vec::new(),
            focusable: false,
        }
    }

    pub fn widget_id(&self) -> WidgetId {
        self.widget_id
    }

    pub fn on_event(&mut self, handler: impl Fn(&Event) -> EventPropagation + 'static) {
        self.event_handlers.push(Box::new(handler));
    }

    pub fn set_focusable(&mut self, focusable: bool) {
        self.focusable = focusable;
    }

    pub fn is_focusable(&self) -> bool {
        self.focusable
    }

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
