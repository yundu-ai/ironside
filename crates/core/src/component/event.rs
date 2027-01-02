use std::path::PathBuf;

use crate::hardware::HardwareInputEvent;
use crate::native_control::NativeControlEvent;
use crate::types::WidgetId;

use super::overlay::DismissReason;

/// Controls event propagation and default-action cancellation during 3-phase DOM dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPropagation {
    Continue,
    Stop,
    StopImmediate,
    PreventDefault,
    StopAndPreventDefault,
    StopImmediateAndPreventDefault,
}

impl EventPropagation {
    /// Returns `true` when propagation to subsequent nodes in the path should stop.
    pub const fn stops_propagation(&self) -> bool {
        matches!(
            self,
            Self::Stop
                | Self::StopImmediate
                | Self::StopAndPreventDefault
                | Self::StopImmediateAndPreventDefault
        )
    }

    /// Returns `true` when remaining handlers on the current node should also be skipped.
    pub const fn stops_immediate(&self) -> bool {
        matches!(
            self,
            Self::StopImmediate | Self::StopImmediateAndPreventDefault
        )
    }

    /// Returns `true` when the runtime's default action (e.g. Tab focus cycling) should be prevented.
    pub const fn prevents_default(&self) -> bool {
        matches!(
            self,
            Self::PreventDefault
                | Self::StopAndPreventDefault
                | Self::StopImmediateAndPreventDefault
        )
    }
}

pub type EventHandler = Box<dyn Fn(&Event) -> EventPropagation>;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    Pointer(PointerEvent),
    Gesture(GestureEvent),
    Wheel(WheelEvent),
    Keyboard(KeyboardEvent),
    Ime(ImeEvent),
    ExternalDrop(ExternalDropEvent),
    Drag(DragEvent),
    Focus(FocusEvent),
    /// Bubbling focus-gained event dispatched alongside non-bubbling [`Event::Focus`].
    FocusIn(FocusEvent),
    /// Bubbling focus-lost event dispatched alongside non-bubbling [`Event::Focus`].
    FocusOut(FocusEvent),
    Dismiss(DismissEvent),
    Window(WindowEvent),
    /// Inbound event emitted by a `.native()` OS control back to its owning Rust widget (ADR-0041).
    NativeControl(NativeControlEvent),
    /// Physical panel or peripheral event from an embedded MCU or Hardware Preview Bridge (ADR-0044).
    HardwareInput(HardwareInputEvent),
}

impl Event {
    /// Returns the target `WidgetId` for widget-scoped events, or `None` for `Event::Window`
    /// and board-level `Event::HardwareInput`.
    pub fn target_widget_id(&self) -> Option<WidgetId> {
        match self {
            Event::Pointer(e) => Some(e.widget_id),
            Event::Gesture(e) => Some(e.widget_id),
            Event::Wheel(e) => Some(e.widget_id),
            Event::Keyboard(e) => Some(e.widget_id),
            Event::Ime(e) => Some(e.widget_id),
            Event::ExternalDrop(e) => Some(e.widget_id),
            Event::Drag(e) => Some(e.widget_id),
            Event::Focus(e) | Event::FocusIn(e) | Event::FocusOut(e) => Some(e.widget_id),
            Event::Dismiss(e) => Some(e.widget_id),
            Event::Window(_) => None,
            Event::NativeControl(e) => Some(e.widget_id()),
            Event::HardwareInput(_) => None,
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
    /// Pointer position in root viewport logical coordinates.
    pub position: (f32, f32),
    /// Pointer position relative to the receiving widget's layout origin when resolved by runtime.
    pub local_position: Option<(f32, f32)>,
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
            local_position: None,
            button,
            kind: PointerEventKind::Down,
            pointer_type: PointerType::Mouse,
            pointer_id: 0,
            click_count: 1,
            modifiers: Modifiers::default(),
        }
    }

    /// Returns widget-local logical coordinates when available, falling back to [`Self::position`].
    pub fn local_position(&self) -> (f32, f32) {
        self.local_position.unwrap_or(self.position)
    }

    /// Attaches resolved widget-local coordinates to this pointer event.
    pub fn with_local_position(mut self, local: (f32, f32)) -> Self {
        self.local_position = Some(local);
        self
    }
}

/// Cardinal swipe direction recognized by multi-touch and trackpad gesture recognizers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwipeDirection {
    Left,
    Right,
    Up,
    Down,
}

/// High-level recognized multi-touch or pointer gesture payload.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum GestureKind {
    Pinch {
        scale: f32,
        delta: f32,
        center: (f32, f32),
    },
    Pan {
        delta: (f32, f32),
        velocity: (f32, f32),
        center: (f32, f32),
    },
    Rotate {
        angle_rad: f32,
        center: (f32, f32),
    },
    LongPress {
        position: (f32, f32),
    },
    Swipe {
        direction: SwipeDirection,
        velocity: f32,
    },
}

/// High-level gesture event targeting a widget.
#[derive(Debug, Clone, PartialEq)]
pub struct GestureEvent {
    pub widget_id: WidgetId,
    pub kind: GestureKind,
    pub modifiers: Modifiers,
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

/// Visual and semantic effect of an active Drag-and-Drop operation (WHATWG HTML §6.11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DropEffect {
    None,
    #[default]
    Copy,
    Move,
    Link,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ExternalDropKind {
    Enter {
        payload: DropPayload,
        position: (f32, f32),
    },
    Hover {
        payload: DropPayload,
        position: (f32, f32),
    },
    Leave,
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

/// MIME-typed payload transferred by an internal widget Drag-and-Drop operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragPayload {
    pub mime: String,
    pub data: String,
}

impl DragPayload {
    /// Constructs a `text/plain` drag payload.
    pub fn text(data: impl Into<String>) -> Self {
        Self {
            mime: "text/plain".to_string(),
            data: data.into(),
        }
    }
}

/// Lifecycle phase of an internal widget [`DragEvent`].
#[derive(Debug, Clone, PartialEq)]
pub enum DragEventKind {
    Start {
        payload: DragPayload,
        position: (f32, f32),
    },
    Enter {
        payload: DragPayload,
        position: (f32, f32),
    },
    Over {
        payload: DragPayload,
        position: (f32, f32),
    },
    Leave,
    Drop {
        payload: DragPayload,
        position: (f32, f32),
    },
    End {
        dropped: bool,
    },
}

/// Internal widget-to-widget Drag-and-Drop event.
#[derive(Debug, Clone, PartialEq)]
pub struct DragEvent {
    pub widget_id: WidgetId,
    pub kind: DragEventKind,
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
    FullscreenChanged(bool),
}
