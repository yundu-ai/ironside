use std::path::PathBuf;

use crate::types::WidgetId;

use super::overlay::DismissReason;

/// Controls whether an event continues bubbling to ancestor widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPropagation {
    Continue,
    Stop,
}

pub type EventHandler = Box<dyn Fn(&Event) -> EventPropagation>;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    Pointer(PointerEvent),
    Wheel(WheelEvent),
    Keyboard(KeyboardEvent),
    Ime(ImeEvent),
    ExternalDrop(ExternalDropEvent),
    Focus(FocusEvent),
    Dismiss(DismissEvent),
    Window(WindowEvent),
}

impl Event {
    /// Returns the target `WidgetId` for widget-scoped events, or `None` for `Event::Window`.
    pub fn target_widget_id(&self) -> Option<WidgetId> {
        match self {
            Event::Pointer(e) => Some(e.widget_id),
            Event::Wheel(e) => Some(e.widget_id),
            Event::Keyboard(e) => Some(e.widget_id),
            Event::Ime(e) => Some(e.widget_id),
            Event::ExternalDrop(e) => Some(e.widget_id),
            Event::Focus(e) => Some(e.widget_id),
            Event::Dismiss(e) => Some(e.widget_id),
            Event::Window(_) => None,
        }
    }
}

/// Overlay dismiss request dispatched to the overlay root widget (ADR-0017 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DismissEvent {
    pub widget_id: WidgetId,
    pub reason: DismissReason,
}

/// Lifecycle phase of a [`PointerEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PointerEventKind {
    Down,
    Up,
    Move,
    Enter,
    Leave,
    Cancel,
}

/// Physical input device kind producing a [`PointerEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerType {
    Mouse,
    Touch,
    Pen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerEvent {
    pub widget_id: WidgetId,
    pub position: (f32, f32),
    pub button: PointerButton,
    pub kind: PointerEventKind,
    pub pointer_type: PointerType,
    pub pointer_id: u64,
    pub click_count: u8,
    pub modifiers: Modifiers,
}

impl PointerEvent {
    /// Constructs a primary single-click mouse `Down` event at logical `position`.
    pub fn down(widget_id: WidgetId, position: (f32, f32), button: PointerButton) -> Self {
        Self {
            widget_id,
            position,
            button,
            kind: PointerEventKind::Down,
            pointer_type: PointerType::Mouse,
            pointer_id: 0,
            click_count: 1,
            modifiers: Modifiers::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// Scroll offset delta carried by [`WheelEvent`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollDelta {
    Lines(f32, f32),
    Pixels(f32, f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WheelEvent {
    pub widget_id: WidgetId,
    pub delta: ScrollDelta,
    pub position: (f32, f32),
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardEvent {
    pub widget_id: WidgetId,
    pub key: Key,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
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
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Space,
    F(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    /// Returns `true` when the platform's primary shortcut modifier is held (`meta` on macOS,
    /// `ctrl` on other platforms).
    pub const fn primary(self) -> bool {
        self.primary_for(cfg!(target_os = "macos"))
    }

    /// Evaluates [`Self::primary`] for an explicit platform flag (`true` = macOS, `false` = other).
    pub const fn primary_for(self, is_macos: bool) -> bool {
        if is_macos { self.meta } else { self.ctrl }
    }
}

/// IME composition and external text commit event targeting the focused widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImeEvent {
    pub widget_id: WidgetId,
    pub kind: ImeEventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImeEventKind {
    Enabled,
    Preedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    Commit(String),
    Disabled,
}

/// Metadata for a file dropped from the host OS or browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedFile {
    pub name: String,
    pub path: Option<PathBuf>,
    pub size: Option<u64>,
    pub handle: u64,
}

/// Payload carried by an external OS or browser drop operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DropPayload {
    Files(Vec<DroppedFile>),
    Url(String),
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ExternalDropKind {
    Hover {
        payload: DropPayload,
        position: (f32, f32),
    },
    Drop {
        payload: DropPayload,
        position: (f32, f32),
    },
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternalDropEvent {
    pub widget_id: WidgetId,
    pub kind: ExternalDropKind,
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
