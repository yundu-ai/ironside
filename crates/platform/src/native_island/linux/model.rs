//! Pure-Rust X11 coordinate clamping, UTF-8 editing state machine, backend seam, and Wayland fallback.

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::super::{
    NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeIslandUnsupportedReason,
    NativeViewHost,
};

fn sanitize_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

/// Converts a logical rectangle into X11 physical coordinates, clamping width and height to `>= 1`
/// so the X server never rejects `CreateWindow` / `ConfigureWindow` with `BadValue`.
pub fn logical_to_x11_rect(rect: Rect<f32>, scale_factor: f32) -> (i16, i16, u16, u16) {
    let scale = f64::from(sanitize_scale(scale_factor));
    let coord = |v: f32| -> i16 {
        if !v.is_finite() {
            return 0;
        }
        (f64::from(v) * scale)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    };
    let extent = |v: f32| -> u16 {
        if !v.is_finite() {
            return 1;
        }
        (f64::from(v) * scale)
            .round()
            .clamp(1.0, f64::from(u16::MAX)) as u16
    };
    (
        coord(rect.x),
        coord(rect.y),
        extent(rect.width),
        extent(rect.height),
    )
}

/// Normalized keyboard editing operations handled by the X11 child-window text buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11KeyInput {
    Text(String),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
}

/// Maps an X11 keysym into an [`X11KeyInput`] editing operation.
pub fn map_keysym_to_input(keysym: u32) -> Option<X11KeyInput> {
    match keysym {
        0xff08 => Some(X11KeyInput::Backspace),
        0xffff => Some(X11KeyInput::Delete),
        0xff51 => Some(X11KeyInput::Left),
        0xff53 => Some(X11KeyInput::Right),
        0xff50 => Some(X11KeyInput::Home),
        0xff57 => Some(X11KeyInput::End),
        0x0020..=0x007e | 0x00a0..=0x00ff => {
            char::from_u32(keysym).map(|ch| X11KeyInput::Text(ch.to_string()))
        }
        0x0100_0000..=0x0110_ffff => {
            let scalar = keysym - 0x0100_0000;
            char::from_u32(scalar)
                .filter(|ch| !ch.is_control())
                .map(|ch| X11KeyInput::Text(ch.to_string()))
        }
        _ => None,
    }
}

fn clamp_char_boundary(text: &str, idx: usize) -> usize {
    let mut pos = idx.min(text.len());
    while pos > 0 && !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Applies an [`X11KeyInput`] to a UTF-8 buffer and byte-offset caret, returning whether text changed.
pub fn apply_key_input(text: &mut String, caret: &mut usize, input: &X11KeyInput) -> bool {
    *caret = clamp_char_boundary(text, *caret);
    match input {
        X11KeyInput::Text(fragment) => {
            let clean: String = fragment.chars().filter(|ch| !ch.is_control()).collect();
            if clean.is_empty() {
                return false;
            }
            text.insert_str(*caret, &clean);
            *caret += clean.len();
            true
        }
        X11KeyInput::Backspace => {
            if *caret == 0 {
                return false;
            }
            let prev = text[..*caret]
                .char_indices()
                .next_back()
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            text.replace_range(prev..*caret, "");
            *caret = prev;
            true
        }
        X11KeyInput::Delete => {
            if *caret >= text.len() {
                return false;
            }
            let next_len = text[*caret..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0);
            if next_len == 0 {
                return false;
            }
            text.replace_range(*caret..(*caret + next_len), "");
            true
        }
        X11KeyInput::Left => {
            if *caret > 0 {
                *caret = text[..*caret]
                    .char_indices()
                    .next_back()
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
            }
            false
        }
        X11KeyInput::Right => {
            if *caret < text.len() {
                if let Some(ch) = text[*caret..].chars().next() {
                    *caret += ch.len_utf8();
                }
            }
            false
        }
        X11KeyInput::Home => {
            *caret = 0;
            false
        }
        X11KeyInput::End => {
            *caret = text.len();
            false
        }
    }
}

/// Raw inbound X11 events polled from the dedicated X11 connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11RawEvent<W> {
    Expose { window: W },
    ButtonPress { window: W },
    FocusIn { window: W },
    FocusOut { window: W },
    KeyPress { window: W, input: X11KeyInput },
    DestroyNotify { window: W },
    ParentDestroyed,
}

/// Low-level X11 protocol seam decoupled from [`X11HostCore`] for cross-platform offline testing.
pub trait X11Backend {
    type WindowId: Copy + Eq + Hash + Debug;

    fn create_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
    ) -> Result<Self::WindowId, NativeIslandError>;
    fn configure_window(&mut self, window: Self::WindowId, rect: (i16, i16, u16, u16));
    fn redraw_text(
        &mut self,
        window: Self::WindowId,
        text: &str,
        placeholder: &str,
        caret: usize,
        focused: bool,
    );
    fn focus_window(&mut self, window: Self::WindowId);
    fn focus_parent(&mut self);
    fn destroy_window(&mut self, window: Self::WindowId);
    fn flush(&mut self);
    fn poll_raw_events(&mut self) -> Vec<X11RawEvent<Self::WindowId>>;
}

#[derive(Debug, Clone)]
struct X11FieldRecord<W> {
    window: W,
    logical_frame: Rect<f32>,
    physical_rect: (i16, i16, u16, u16),
    text: String,
    placeholder: String,
    caret: usize,
    focused: bool,
}

/// Pure-Rust X11 native view island state machine driving any [`X11Backend`].
pub struct X11HostCore<B: X11Backend> {
    backend: B,
    scale_factor: f32,
    parent_alive: bool,
    fields: HashMap<WidgetId, X11FieldRecord<B::WindowId>>,
    window_to_widget: HashMap<B::WindowId, WidgetId>,
    pending_events: Vec<X11RawEvent<B::WindowId>>,
    pending_outbound: Vec<NativeIslandEvent>,
}

impl<B: X11Backend> X11HostCore<B> {
    pub fn new(backend: B, scale_factor: f32) -> Self {
        Self {
            backend,
            scale_factor: sanitize_scale(scale_factor),
            parent_alive: true,
            fields: HashMap::new(),
            window_to_widget: HashMap::new(),
            pending_events: Vec::new(),
            pending_outbound: Vec::new(),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    pub fn field_count(&self) -> usize {
        self.fields.len()
    }

    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        let next = sanitize_scale(scale_factor);
        if (next - self.scale_factor).abs() <= f32::EPSILON {
            return;
        }
        self.scale_factor = next;
        if !self.parent_alive {
            return;
        }
        let mut ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        let mut dirty = false;
        for id in ids {
            if let Some(rec) = self.fields.get_mut(&id) {
                let rect = logical_to_x11_rect(rec.logical_frame, self.scale_factor);
                if rect != rec.physical_rect {
                    rec.physical_rect = rect;
                    self.backend.configure_window(rec.window, rect);
                    self.backend.redraw_text(
                        rec.window,
                        &rec.text,
                        &rec.placeholder,
                        rec.caret,
                        rec.focused,
                    );
                    dirty = true;
                }
            }
        }
        if dirty {
            self.backend.flush();
        }
    }

    fn poll_destruction_events(&mut self) {
        let polled = self.backend.poll_raw_events();
        for ev in polled {
            match ev {
                X11RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.fields.clear();
                    self.window_to_widget.clear();
                }
                X11RawEvent::DestroyNotify { window } => {
                    if let Some(id) = self.window_to_widget.remove(&window) {
                        if let Some(rec) = self.fields.remove(&id) {
                            if rec.focused {
                                self.pending_outbound
                                    .push(NativeIslandEvent::Blurred { id });
                            }
                        }
                    }
                }
                other => self.pending_events.push(other),
            }
        }
    }

    fn cleanup_all(&mut self) {
        self.poll_destruction_events();
        self.pending_events.clear();
        self.pending_outbound.clear();
        if !self.parent_alive || self.fields.is_empty() {
            self.fields.clear();
            self.window_to_widget.clear();
            return;
        }
        let mut ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        if ids
            .iter()
            .any(|id| self.fields.get(id).is_some_and(|rec| rec.focused))
        {
            self.backend.focus_parent();
        }
        for id in ids {
            if let Some(rec) = self.fields.remove(&id) {
                self.window_to_widget.remove(&rec.window);
                self.backend.destroy_window(rec.window);
            }
        }
        self.backend.flush();
    }
}

impl<B: X11Backend> NativeViewHost for X11HostCore<B> {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        if !self.parent_alive {
            return;
        }
        if self.fields.contains_key(&id) {
            self.destroy(id);
        }
        let rect = logical_to_x11_rect(frame, self.scale_factor);
        let Ok(window) = self.backend.create_child_window(rect) else {
            return;
        };
        let text = value.to_string();
        let caret = text.len();
        self.backend
            .redraw_text(window, &text, placeholder, caret, false);
        self.backend.flush();
        self.window_to_widget.insert(window, id);
        self.fields.insert(
            id,
            X11FieldRecord {
                window,
                logical_frame: frame,
                physical_rect: rect,
                text,
                placeholder: placeholder.to_string(),
                caret,
                focused: false,
            },
        );
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        if !self.parent_alive {
            return;
        }
        if let Some(rec) = self.fields.get_mut(&id) {
            rec.logical_frame = frame;
            let rect = logical_to_x11_rect(frame, self.scale_factor);
            if rect != rec.physical_rect {
                rec.physical_rect = rect;
                self.backend.configure_window(rec.window, rect);
                self.backend.redraw_text(
                    rec.window,
                    &rec.text,
                    &rec.placeholder,
                    rec.caret,
                    rec.focused,
                );
                self.backend.flush();
            }
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        if !self.parent_alive {
            return;
        }
        if let Some(rec) = self.fields.get_mut(&id) {
            rec.text = value.to_string();
            rec.caret = rec.text.len();
            self.backend.redraw_text(
                rec.window,
                &rec.text,
                &rec.placeholder,
                rec.caret,
                rec.focused,
            );
            self.backend.flush();
        }
    }

    fn blur(&mut self, id: WidgetId) {
        if !self.parent_alive {
            return;
        }
        if let Some(rec) = self.fields.get_mut(&id) {
            if rec.focused {
                rec.focused = false;
                self.backend.focus_parent();
                self.backend
                    .redraw_text(rec.window, &rec.text, &rec.placeholder, rec.caret, false);
                self.backend.flush();
            }
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        self.poll_destruction_events();
        let Some(rec) = self.fields.remove(&id) else {
            return;
        };
        self.window_to_widget.remove(&rec.window);
        if !self.parent_alive {
            return;
        }
        if rec.focused {
            self.backend.focus_parent();
        }
        self.backend.destroy_window(rec.window);
        self.backend.flush();
    }

    fn update_viewport(&mut self, _logical_size: Size<f32>, scale_factor: f32) {
        self.set_scale_factor(scale_factor);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        let mut raw_events = std::mem::take(&mut self.pending_events);
        raw_events.extend(self.backend.poll_raw_events());
        let mut out = std::mem::take(&mut self.pending_outbound);
        let mut needs_flush = false;

        for event in raw_events {
            match event {
                X11RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.fields.clear();
                    self.window_to_widget.clear();
                }
                X11RawEvent::DestroyNotify { window } => {
                    if let Some(id) = self.window_to_widget.remove(&window) {
                        if let Some(rec) = self.fields.remove(&id) {
                            if rec.focused {
                                out.push(NativeIslandEvent::Blurred { id });
                            }
                        }
                    }
                }
                X11RawEvent::Expose { window } => {
                    if let Some(&id) = self.window_to_widget.get(&window) {
                        if let Some(rec) = self.fields.get(&id) {
                            self.backend.redraw_text(
                                rec.window,
                                &rec.text,
                                &rec.placeholder,
                                rec.caret,
                                rec.focused,
                            );
                            needs_flush = true;
                        }
                    }
                }
                X11RawEvent::ButtonPress { window } => {
                    if let Some(&id) = self.window_to_widget.get(&window) {
                        if let Some(rec) = self.fields.get_mut(&id) {
                            self.backend.focus_window(rec.window);
                            if !rec.focused {
                                rec.focused = true;
                                out.push(NativeIslandEvent::Focused { id });
                            }
                            self.backend.redraw_text(
                                rec.window,
                                &rec.text,
                                &rec.placeholder,
                                rec.caret,
                                true,
                            );
                            needs_flush = true;
                        }
                    }
                }
                X11RawEvent::FocusIn { window } => {
                    if let Some(&id) = self.window_to_widget.get(&window) {
                        if let Some(rec) = self.fields.get_mut(&id) {
                            if !rec.focused {
                                rec.focused = true;
                                out.push(NativeIslandEvent::Focused { id });
                                self.backend.redraw_text(
                                    rec.window,
                                    &rec.text,
                                    &rec.placeholder,
                                    rec.caret,
                                    true,
                                );
                                needs_flush = true;
                            }
                        }
                    }
                }
                X11RawEvent::FocusOut { window } => {
                    if let Some(&id) = self.window_to_widget.get(&window) {
                        if let Some(rec) = self.fields.get_mut(&id) {
                            if rec.focused {
                                rec.focused = false;
                                out.push(NativeIslandEvent::Blurred { id });
                                self.backend.redraw_text(
                                    rec.window,
                                    &rec.text,
                                    &rec.placeholder,
                                    rec.caret,
                                    false,
                                );
                                needs_flush = true;
                            }
                        }
                    }
                }
                X11RawEvent::KeyPress { window, input } => {
                    if let Some(&id) = self.window_to_widget.get(&window) {
                        if let Some(rec) = self.fields.get_mut(&id) {
                            let changed = apply_key_input(&mut rec.text, &mut rec.caret, &input);
                            self.backend.redraw_text(
                                rec.window,
                                &rec.text,
                                &rec.placeholder,
                                rec.caret,
                                rec.focused,
                            );
                            needs_flush = true;
                            if changed {
                                out.push(NativeIslandEvent::TextChanged {
                                    id,
                                    value: rec.text.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }

        if needs_flush && self.parent_alive {
            self.backend.flush();
        }
        out
    }

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::x11_child_window()
    }
}

impl<B: X11Backend> Drop for X11HostCore<B> {
    fn drop(&mut self) {
        self.cleanup_all();
    }
}

/// Explicit Wayland fallback host declaring [`NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed`].
///
/// All host calls are safe idempotent no-ops and focus is never claimed, ensuring keyboard input
/// stays routed to GPU fallback controls (`ADR-0011`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WaylandFallbackHost;

impl WaylandFallbackHost {
    pub const fn new() -> Self {
        Self
    }
}

impl NativeViewHost for WaylandFallbackHost {
    fn create_text_input(
        &mut self,
        _id: WidgetId,
        _frame: Rect<f32>,
        _value: &str,
        _placeholder: &str,
    ) {
    }

    fn update_frame(&mut self, _id: WidgetId, _frame: Rect<f32>) {}

    fn update_text(&mut self, _id: WidgetId, _value: &str) {}

    fn blur(&mut self, _id: WidgetId) {}

    fn destroy(&mut self, _id: WidgetId) {}

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::unsupported(
            NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
        )
    }
}
