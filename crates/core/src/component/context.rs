use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::types::WidgetId;

use super::event::{Event, EventHandler, EventPropagation};

type StoredState = (TypeId, Box<dyn Any>);

/// Type-erased, keyed local state store owned by the runtime for a mounted `WidgetId`.
#[derive(Default)]
pub struct LocalStateStore {
    slots: RefCell<HashMap<String, StoredState>>,
}

impl LocalStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the stored state for `key`, initializing it via `init` on first access.
    ///
    /// In debug builds, reusing the same key with a different type triggers a debug assertion.
    pub fn get_or_insert_with<T: Clone + 'static>(&self, key: &str, init: impl FnOnce() -> T) -> T {
        {
            let slots = self.slots.borrow();
            if let Some((tid, boxed)) = slots.get(key) {
                if *tid == TypeId::of::<T>() {
                    return boxed.downcast_ref::<T>().expect("TypeId matched").clone();
                }
                debug_assert_eq!(
                    *tid,
                    TypeId::of::<T>(),
                    "LocalStateStore key `{key}` accessed with mismatched type"
                );
            }
        }
        let value = init();
        self.slots.borrow_mut().insert(
            key.to_string(),
            (TypeId::of::<T>(), Box::new(value.clone())),
        );
        value
    }

    /// Returns the number of initialized state slots.
    pub fn len(&self) -> usize {
        self.slots.borrow().len()
    }

    /// Returns `true` when no local state slots have been initialized.
    pub fn is_empty(&self) -> bool {
        self.slots.borrow().is_empty()
    }
}

impl fmt::Debug for LocalStateStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalStateStore")
            .field("slot_count", &self.len())
            .finish()
    }
}

/// Extracted event handlers and focus/inert metadata produced by `Component::build`.
pub struct BuildContextParts {
    pub event_handlers: Vec<EventHandler>,
    pub capture_handlers: Vec<EventHandler>,
    pub focusable: bool,
    pub tab_index: Option<i32>,
    pub inert: bool,
}

/// Context provided by `Runtime` during `Component::build`.
pub struct BuildContext {
    widget_id: WidgetId,
    event_handlers: Vec<EventHandler>,
    capture_handlers: Vec<EventHandler>,
    focusable: bool,
    tab_index: Option<i32>,
    inert: bool,
    focused: bool,
    caret_visible: bool,
    caret_requested: Cell<bool>,
    local_state: Rc<LocalStateStore>,
}

impl BuildContext {
    pub fn new(widget_id: WidgetId) -> Self {
        Self {
            widget_id,
            event_handlers: Vec::new(),
            capture_handlers: Vec::new(),
            focusable: false,
            tab_index: None,
            inert: false,
            focused: false,
            caret_visible: true,
            caret_requested: Cell::new(false),
            local_state: Rc::new(LocalStateStore::new()),
        }
    }

    /// Attaches the runtime-owned local state store for this widget (set by the reconciler).
    pub fn with_local_state(mut self, local_state: Rc<LocalStateStore>) -> Self {
        self.local_state = local_state;
        self
    }

    /// Retrieves or initializes a runtime-retained local state value scoped to this `WidgetId`.
    ///
    /// Values survive parent component rebuilds whenever the reconciler reuses this widget, and
    /// are dropped automatically when the widget unmounts.
    pub fn use_state<T: Clone + 'static>(&self, key: &str, init: impl FnOnce() -> T) -> T {
        self.local_state.get_or_insert_with(key, init)
    }

    /// Marks whether the runtime currently focuses this widget (set by the reconciler).
    pub fn with_focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets the runtime's current caret blink phase (set by the reconciler).
    pub fn with_caret_visible(mut self, visible: bool) -> Self {
        self.caret_visible = visible;
        self
    }

    /// Whether a text caret should be painted in this frame (CSS UI 4 `caret-animation: auto`).
    ///
    /// Calling this tells the runtime that this widget draws a caret: while it holds focus the
    /// runtime blinks the caret and rebuilds the widget at each phase change, and it restarts the
    /// blink (caret shown) whenever focus arrives or the widget receives keyboard or IME input.
    pub fn caret_visible(&self) -> bool {
        self.caret_requested.set(true);
        self.caret_visible
    }

    /// Returns `true` when the build called [`BuildContext::caret_visible`].
    pub fn caret_requested(&self) -> bool {
        self.caret_requested.get()
    }

    /// Returns `true` when the runtime currently focuses this widget.
    ///
    /// Unlike state a component tracks itself from `Event::Focus`, this survives the component
    /// being rebuilt by an ancestor, because the runtime owns focus by widget id.
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn widget_id(&self) -> WidgetId {
        self.widget_id
    }

    pub fn on_event(&mut self, handler: impl Fn(&Event) -> EventPropagation + 'static) {
        self.event_handlers.push(Box::new(handler));
    }

    /// Registers an event listener invoked during Phase 1 (Capture) and Phase 2 (Target)
    /// before bubble-phase handlers.
    pub fn on_event_capture(&mut self, handler: impl Fn(&Event) -> EventPropagation + 'static) {
        self.capture_handlers.push(Box::new(handler));
    }

    pub fn set_focusable(&mut self, focusable: bool) {
        self.focusable = focusable;
    }

    pub fn is_focusable(&self) -> bool {
        self.focusable
    }

    /// Sets HTML §6.6 `tabindex`: `< 0` allows programmatic/pointer focus but skips Tab order,
    /// `0` participates in document preorder, `> 0` precedes `0` in ascending `(tab_index, preorder)`.
    pub fn set_tab_index(&mut self, tab_index: Option<i32>) {
        self.tab_index = tab_index;
    }

    pub fn tab_index(&self) -> Option<i32> {
        self.tab_index
    }

    /// Marks this component's subtree as `inert` (excluded from focus and pointer hit-testing).
    pub fn set_inert(&mut self, inert: bool) {
        self.inert = inert;
    }

    pub fn is_inert(&self) -> bool {
        self.inert
    }

    pub fn into_event_handlers(self) -> Vec<EventHandler> {
        self.event_handlers
    }

    /// Consumes the context and returns `(event_handlers, focusable)`.
    pub fn into_parts(self) -> (Vec<EventHandler>, bool) {
        (self.event_handlers, self.focusable)
    }

    /// Consumes the context and returns all handlers and focus/inert metadata for `Runtime`.
    pub fn into_mount_parts(self) -> BuildContextParts {
        BuildContextParts {
            event_handlers: self.event_handlers,
            capture_handlers: self.capture_handlers,
            focusable: self.focusable,
            tab_index: self.tab_index,
            inert: self.inert,
        }
    }
}

impl fmt::Debug for BuildContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BuildContext")
            .field("widget_id", &self.widget_id)
            .field("event_handler_count", &self.event_handlers.len())
            .field("capture_handler_count", &self.capture_handlers.len())
            .field("focusable", &self.focusable)
            .field("tab_index", &self.tab_index)
            .field("inert", &self.inert)
            .finish()
    }
}
