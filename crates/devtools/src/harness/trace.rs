//! Deterministic UI interaction trace serialization and headless CI replay (ADR-0037 §1).

use std::fs;
use std::path::Path;
use std::time::Duration;

use ironside_core::component::{Key, Modifiers, PointerButton, ScrollDelta};
use ironside_core::geometry::{Point, Size};
use ironside_engine::runtime::DisplayRefreshRate;
use serde::{Deserialize, Serialize};

use super::locator::Locator;
use super::{HarnessError, TestHarness};

/// Schema version embedded in every serialized [`UiInteractionTrace`].
pub const UI_TRACE_FORMAT_VERSION: u32 = 1;

/// Serializable mirror of [`PointerButton`] for JSON trace persistence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TracePointerButton {
    #[default]
    Left,
    Middle,
    Right,
}

impl From<PointerButton> for TracePointerButton {
    fn from(button: PointerButton) -> Self {
        match button {
            PointerButton::Left => Self::Left,
            PointerButton::Middle => Self::Middle,
            PointerButton::Right => Self::Right,
        }
    }
}

impl From<TracePointerButton> for PointerButton {
    fn from(button: TracePointerButton) -> Self {
        match button {
            TracePointerButton::Left => Self::Left,
            TracePointerButton::Middle => Self::Middle,
            TracePointerButton::Right => Self::Right,
        }
    }
}

/// Serializable mirror of [`Modifiers`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceModifiers {
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub meta: bool,
}

impl From<Modifiers> for TraceModifiers {
    fn from(m: Modifiers) -> Self {
        Self {
            shift: m.shift,
            ctrl: m.ctrl,
            alt: m.alt,
            meta: m.meta,
        }
    }
}

impl From<TraceModifiers> for Modifiers {
    fn from(m: TraceModifiers) -> Self {
        Self {
            shift: m.shift,
            ctrl: m.ctrl,
            alt: m.alt,
            meta: m.meta,
        }
    }
}

/// Serializable mirror of [`Key`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TraceKey {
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

impl From<&Key> for TraceKey {
    fn from(key: &Key) -> Self {
        match key {
            Key::Character(s) => Self::Character(s.clone()),
            Key::Enter => Self::Enter,
            Key::Escape => Self::Escape,
            Key::Backspace => Self::Backspace,
            Key::Tab => Self::Tab,
            Key::ArrowUp => Self::ArrowUp,
            Key::ArrowDown => Self::ArrowDown,
            Key::ArrowLeft => Self::ArrowLeft,
            Key::ArrowRight => Self::ArrowRight,
            Key::Delete => Self::Delete,
            Key::Home => Self::Home,
            Key::End => Self::End,
            Key::PageUp => Self::PageUp,
            Key::PageDown => Self::PageDown,
            Key::Insert => Self::Insert,
            Key::Space => Self::Space,
            Key::F(n) => Self::F(*n),
            other => Self::Character(format!("{other:?}")),
        }
    }
}

impl From<&TraceKey> for Key {
    fn from(key: &TraceKey) -> Self {
        match key {
            TraceKey::Character(s) => Self::Character(s.clone()),
            TraceKey::Enter => Self::Enter,
            TraceKey::Escape => Self::Escape,
            TraceKey::Backspace => Self::Backspace,
            TraceKey::Tab => Self::Tab,
            TraceKey::ArrowUp => Self::ArrowUp,
            TraceKey::ArrowDown => Self::ArrowDown,
            TraceKey::ArrowLeft => Self::ArrowLeft,
            TraceKey::ArrowRight => Self::ArrowRight,
            TraceKey::Delete => Self::Delete,
            TraceKey::Home => Self::Home,
            TraceKey::End => Self::End,
            TraceKey::PageUp => Self::PageUp,
            TraceKey::PageDown => Self::PageDown,
            TraceKey::Insert => Self::Insert,
            TraceKey::Space => Self::Space,
            TraceKey::F(n) => Self::F(*n),
        }
    }
}

/// Serializable mirror of [`ScrollDelta`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "delta", rename_all = "snake_case")]
pub enum TraceScrollDelta {
    Lines(f32, f32),
    Pixels(f32, f32),
}

impl From<ScrollDelta> for TraceScrollDelta {
    fn from(delta: ScrollDelta) -> Self {
        match delta {
            ScrollDelta::Lines(x, y) => Self::Lines(x, y),
            ScrollDelta::Pixels(x, y) => Self::Pixels(x, y),
        }
    }
}

impl From<TraceScrollDelta> for ScrollDelta {
    fn from(delta: TraceScrollDelta) -> Self {
        match delta {
            TraceScrollDelta::Lines(x, y) => Self::Lines(x, y),
            TraceScrollDelta::Pixels(x, y) => Self::Pixels(x, y),
        }
    }
}

/// One deterministic user or clock step recorded by [`TestHarness`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TraceAction {
    Click {
        target: Locator,
        #[serde(default)]
        button: TracePointerButton,
    },
    ClickAt {
        x: f32,
        y: f32,
        #[serde(default)]
        button: TracePointerButton,
    },
    DoubleClick {
        target: Locator,
    },
    DoubleClickAt {
        x: f32,
        y: f32,
    },
    Drag {
        from: [f32; 2],
        to: [f32; 2],
        steps: usize,
    },
    DragBetween {
        from: Locator,
        to: Locator,
        steps: usize,
    },
    Scroll {
        target: Locator,
        delta: TraceScrollDelta,
    },
    ScrollAt {
        x: f32,
        y: f32,
        delta: TraceScrollDelta,
    },
    Pinch {
        target: Locator,
        scale_delta: f32,
    },
    PinchAt {
        x: f32,
        y: f32,
        scale_delta: f32,
    },
    Focus {
        target: Locator,
    },
    KeyPress {
        key: TraceKey,
        #[serde(default)]
        modifiers: TraceModifiers,
    },
    TypeText {
        text: String,
    },
    ImePreedit {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<(usize, usize)>,
    },
    ImeCommit {
        text: String,
    },
    ImeCancel,
    AdvanceTime {
        delta_ns: u64,
    },
    Resize {
        width: f32,
        height: f32,
    },
    SetReducedMotion {
        enabled: bool,
    },
    SetDisplayRefreshRate {
        hz: f32,
    },
}

/// Serializable, self-contained UI interaction trace capturing viewport metadata and every input
/// and clock step for deterministic headless CI replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiInteractionTrace {
    pub version: u32,
    pub viewport: [f32; 2],
    pub scale_factor: f32,
    pub actions: Vec<TraceAction>,
}

impl UiInteractionTrace {
    pub fn new(viewport: Size<f32>, scale_factor: f32) -> Self {
        Self {
            version: UI_TRACE_FORMAT_VERSION,
            viewport: [viewport.width, viewport.height],
            scale_factor,
            actions: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), HarnessError> {
        if self.version != UI_TRACE_FORMAT_VERSION {
            return Err(HarnessError::UnsupportedTraceVersion {
                found: self.version,
                expected: UI_TRACE_FORMAT_VERSION,
            });
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, HarnessError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| HarnessError::Serialization(err.to_string()))
    }

    pub fn from_json(json: &str) -> Result<Self, HarnessError> {
        let trace: Self = serde_json::from_str(json)
            .map_err(|err| HarnessError::Serialization(err.to_string()))?;
        trace.validate()?;
        Ok(trace)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), HarnessError> {
        let json = self.to_json()?;
        fs::write(path, json).map_err(|err| HarnessError::Io(err.to_string()))
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, HarnessError> {
        let raw = fs::read_to_string(path).map_err(|err| HarnessError::Io(err.to_string()))?;
        Self::from_json(&raw)
    }
}

/// Summary produced after replaying a [`UiInteractionTrace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayReport {
    pub actions_replayed: usize,
    pub final_clock: Duration,
}

impl TestHarness {
    pub fn trace(&self) -> &UiInteractionTrace {
        &self.trace
    }

    pub fn clear_trace(&mut self) {
        self.trace.actions.clear();
        self.trace.viewport = [self.viewport.width, self.viewport.height];
        self.trace.scale_factor = self.scale_factor;
    }

    pub fn set_recording(&mut self, enabled: bool) {
        self.recording = enabled;
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn export_trace_json(&self) -> Result<String, HarnessError> {
        self.trace.to_json()
    }

    pub fn save_trace(&self, path: impl AsRef<Path>) -> Result<(), HarnessError> {
        self.trace.save(path)
    }

    /// Replays a [`UiInteractionTrace`] step-by-step against this harness without mutating the
    /// harness's own recording buffer.
    pub fn replay_trace(
        &mut self,
        trace: &UiInteractionTrace,
    ) -> Result<ReplayReport, HarnessError> {
        trace.validate()?;
        let prev_replaying = self.replaying;
        self.replaying = true;

        let result = self.replay_trace_inner(trace);
        self.replaying = prev_replaying;
        result
    }

    /// Parses and replays a serialized JSON interaction trace.
    pub fn replay_trace_json(&mut self, json: &str) -> Result<ReplayReport, HarnessError> {
        let trace = UiInteractionTrace::from_json(json)?;
        self.replay_trace(&trace)
    }

    /// Loads a trace JSON file from disk and replays it deterministically.
    pub fn replay_trace_file(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<ReplayReport, HarnessError> {
        let trace = UiInteractionTrace::load(path)?;
        self.replay_trace(&trace)
    }

    fn replay_trace_inner(
        &mut self,
        trace: &UiInteractionTrace,
    ) -> Result<ReplayReport, HarnessError> {
        self.set_scale_factor(trace.scale_factor);
        let target_vp = Size::new(trace.viewport[0].max(1.0), trace.viewport[1].max(1.0));
        if (self.viewport.width - target_vp.width).abs() > f32::EPSILON
            || (self.viewport.height - target_vp.height).abs() > f32::EPSILON
        {
            self.viewport = target_vp;
            self.relayout();
        }

        for action in &trace.actions {
            match action {
                TraceAction::Click { target, button } => {
                    let _ = self.click_with_button(target.clone(), (*button).into())?;
                }
                TraceAction::ClickAt { x, y, button } => {
                    let _ = self.click_at_with_button(Point::new(*x, *y), (*button).into())?;
                }
                TraceAction::DoubleClick { target } => {
                    let _ = self.double_click(target.clone())?;
                }
                TraceAction::DoubleClickAt { x, y } => {
                    let _ = self.double_click_at(Point::new(*x, *y))?;
                }
                TraceAction::Drag { from, to, steps } => {
                    let _ = self.drag(
                        Point::new(from[0], from[1]),
                        Point::new(to[0], to[1]),
                        *steps,
                    )?;
                }
                TraceAction::DragBetween { from, to, steps } => {
                    let _ = self.drag_between(from.clone(), to.clone(), *steps)?;
                }
                TraceAction::Scroll { target, delta } => {
                    let _ = self.scroll(target.clone(), (*delta).into())?;
                }
                TraceAction::ScrollAt { x, y, delta } => {
                    let _ = self.scroll_at(Point::new(*x, *y), (*delta).into())?;
                }
                TraceAction::Pinch {
                    target,
                    scale_delta,
                } => {
                    let _ = self.pinch(target.clone(), *scale_delta)?;
                }
                TraceAction::PinchAt { x, y, scale_delta } => {
                    let _ = self.pinch_at(Point::new(*x, *y), *scale_delta)?;
                }
                TraceAction::Focus { target } => {
                    let _ = self.focus(target.clone())?;
                }
                TraceAction::KeyPress { key, modifiers } => {
                    let _ = self.press_key(Key::from(key), (*modifiers).into())?;
                }
                TraceAction::TypeText { text } => {
                    let _ = self.type_text(text)?;
                }
                TraceAction::ImePreedit { text, cursor } => {
                    self.ime_preedit(text.clone(), *cursor)?;
                }
                TraceAction::ImeCommit { text } => {
                    self.ime_commit(text.clone())?;
                }
                TraceAction::ImeCancel => {
                    self.ime_cancel()?;
                }
                TraceAction::AdvanceTime { delta_ns } => {
                    let _ = self.advance(Duration::from_nanos(*delta_ns));
                }
                TraceAction::Resize { width, height } => {
                    self.resize(Size::new(*width, *height));
                }
                TraceAction::SetReducedMotion { enabled } => {
                    self.set_reduced_motion(*enabled);
                }
                TraceAction::SetDisplayRefreshRate { hz } => {
                    self.set_display_refresh_rate(DisplayRefreshRate::from_hz(*hz));
                }
            }
        }

        Ok(ReplayReport {
            actions_replayed: trace.actions.len(),
            final_clock: self.now(),
        })
    }
}
