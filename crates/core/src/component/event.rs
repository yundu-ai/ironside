use crate::types::WidgetId;

/// Controls whether an event continues bubbling to ancestor widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPropagation {
    Continue,
    Stop,
}

pub type EventHandler = Box<dyn Fn(&Event) -> EventPropagation>;

#[derive(Debug, Clone)]
pub enum Event {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
    Focus(FocusEvent),
    Window(WindowEvent),
}

impl Event {
    /// Returns the target `WidgetId` for widget-scoped events, or `None` for `Event::Window`.
    pub fn target_widget_id(&self) -> Option<WidgetId> {
        match self {
            Event::Pointer(e) => Some(e.widget_id),
            Event::Keyboard(e) => Some(e.widget_id),
            Event::Focus(e) => Some(e.widget_id),
            Event::Window(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub widget_id: WidgetId,
    pub position: (f32, f32),
    pub button: PointerButton,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardEvent {
    pub widget_id: WidgetId,
    pub key: Key,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Character(String),
    Enter,
    Escape,
    Backspace,
    Tab,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusEvent {
    pub widget_id: WidgetId,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
    Resize(u32, u32),
    Close,
    Focus,
    Blur,
}
