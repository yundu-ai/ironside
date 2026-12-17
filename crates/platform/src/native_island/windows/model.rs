//! Pure-Rust Win32 coordinate conversion, UTF-16 codec, backend seam, and lifecycle state machine.

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::super::{NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeViewHost};

fn sanitize_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

fn round_to_i32(value: f32, scale: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let scaled = (f64::from(value) * f64::from(scale)).round();
    scaled.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// Converts a logical rectangle and HiDPI `scale_factor` into Win32 physical child-window coordinates.
pub fn logical_to_win32_rect(rect: Rect<f32>, scale_factor: f32) -> (i32, i32, i32, i32) {
    let scale = sanitize_scale(scale_factor);
    let x = round_to_i32(rect.x, scale);
    let y = round_to_i32(rect.y, scale);
    let width = round_to_i32(rect.width, scale).max(0);
    let height = round_to_i32(rect.height, scale).max(0);
    (x, y, width, height)
}

/// Encodes a Rust string into a NUL-terminated UTF-16 buffer for Win32 APIs.
///
/// Embedded NUL characters are stripped to preserve Win32 C-string semantics while keeping CJK
/// characters and non-BMP UTF-16 surrogate pairs intact.
pub fn encode_utf16_null(text: &str) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len() + 1);
    let mut unit_buf = [0u16; 2];
    for ch in text.chars() {
        if ch == '\0' {
            continue;
        }
        let encoded = ch.encode_utf16(&mut unit_buf);
        out.extend_from_slice(encoded);
    }
    out.push(0);
    out
}

/// Decodes a Win32 UTF-16 buffer up to the first NUL terminator without panicking on lone surrogates.
pub fn decode_utf16_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Allocates unique non-zero Win32 child control IDs.
#[derive(Debug, Default)]
pub struct Win32ControlIdAllocator {
    next: u16,
    in_use: HashSet<u16>,
}

impl Win32ControlIdAllocator {
    pub fn new() -> Self {
        Self {
            next: 1001,
            in_use: HashSet::new(),
        }
    }

    pub fn allocate(&mut self) -> Result<u16, NativeIslandError> {
        for _ in 0..u16::MAX {
            let candidate = self.next;
            self.next = self.next.wrapping_add(1);
            if candidate == 0 {
                continue;
            }
            if self.in_use.insert(candidate) {
                return Ok(candidate);
            }
        }
        Err(NativeIslandError::HostCreationFailed {
            detail: "exhausted Win32 child control IDs".into(),
        })
    }

    pub fn release(&mut self, control_id: u16) {
        self.in_use.remove(&control_id);
    }
}

/// Raw inbound events captured by the parent `HWND` subclass procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Win32RawEvent<H> {
    TextChanged { handle: H },
    Focused { handle: H },
    Blurred { handle: H },
    ParentDestroyed,
}

/// Low-level Win32 FFI seam decoupled from [`Win32HostCore`] for cross-platform offline testing.
pub trait Win32Backend {
    type Handle: Copy + Eq + Hash + Debug;

    fn ensure_parent_clip_children(&mut self) -> Result<(), NativeIslandError>;
    fn install_subclass(&mut self) -> Result<(), NativeIslandError>;
    fn remove_subclass(&mut self);
    fn create_edit(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        value_utf16: &[u16],
        placeholder_utf16: &[u16],
    ) -> Result<Self::Handle, NativeIslandError>;
    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32));
    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]);
    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16>;
    fn is_focused(&self, handle: Self::Handle) -> bool;
    fn focus_parent(&mut self);
    fn set_edit_visible(&mut self, _handle: Self::Handle, _visible: bool) {}
    fn destroy_edit(&mut self, handle: Self::Handle);
    fn drain_raw_events(&mut self) -> Vec<Win32RawEvent<Self::Handle>>;

    /// Toggles synchronous `EN_CHANGE` echo suppression while writing text from Rust.
    fn set_echo_suppressed(&mut self, _suppressed: bool) {}

    /// Reports whether the parent `HWND` is still alive (false after `WM_NCDESTROY`).
    fn is_parent_alive(&self) -> bool {
        true
    }
}

struct EchoSuppressionGuard<'a, B: Win32Backend + ?Sized> {
    backend: &'a mut B,
}

impl<'a, B: Win32Backend + ?Sized> EchoSuppressionGuard<'a, B> {
    fn new(backend: &'a mut B) -> Self {
        backend.set_echo_suppressed(true);
        Self { backend }
    }

    fn backend_mut(&mut self) -> &mut B {
        self.backend
    }
}

impl<B: Win32Backend + ?Sized> Drop for EchoSuppressionGuard<'_, B> {
    fn drop(&mut self) {
        self.backend.set_echo_suppressed(false);
    }
}

#[derive(Debug, Clone)]
struct Win32FieldRecord<H> {
    handle: H,
    control_id: u16,
    logical_frame: Rect<f32>,
    last_text: String,
    focused: bool,
}

/// Pure-Rust Win32 native view island state machine driving any [`Win32Backend`].
pub struct Win32HostCore<B: Win32Backend> {
    backend: B,
    scale_factor: f32,
    parent_alive: bool,
    subclass_installed: bool,
    tearing_down: bool,
    control_ids: Win32ControlIdAllocator,
    fields: HashMap<WidgetId, Win32FieldRecord<B::Handle>>,
    handle_to_widget: HashMap<B::Handle, WidgetId>,
}

impl<B: Win32Backend> Win32HostCore<B> {
    pub fn new(mut backend: B, scale_factor: f32) -> Result<Self, NativeIslandError> {
        backend.ensure_parent_clip_children()?;
        backend.install_subclass()?;
        Ok(Self {
            backend,
            scale_factor: sanitize_scale(scale_factor),
            parent_alive: true,
            subclass_installed: true,
            tearing_down: false,
            control_ids: Win32ControlIdAllocator::new(),
            fields: HashMap::new(),
            handle_to_widget: HashMap::new(),
        })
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

    pub fn is_parent_alive(&self) -> bool {
        self.parent_alive && self.backend.is_parent_alive()
    }

    /// Updates `scale_factor` and immediately reflows all live `EDIT` child windows in physical pixels.
    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        let next = sanitize_scale(scale_factor);
        if (next - self.scale_factor).abs() <= f32::EPSILON {
            return;
        }
        self.scale_factor = next;
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        let mut live_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        live_ids.sort_by_key(|id| id.as_u64());
        for id in live_ids {
            if let Some(record) = self.fields.get(&id) {
                let rect = logical_to_win32_rect(record.logical_frame, self.scale_factor);
                self.backend.move_edit(record.handle, rect);
            }
        }
    }

    /// Tears down all live children and removes the parent subclass safely regardless of destruction order.
    pub fn teardown(&mut self) {
        if self.tearing_down {
            return;
        }
        for raw in self.backend.drain_raw_events() {
            if matches!(raw, Win32RawEvent::ParentDestroyed) {
                self.parent_alive = false;
                self.subclass_installed = false;
            }
        }
        if !self.backend.is_parent_alive() {
            self.parent_alive = false;
            self.subclass_installed = false;
        }
        self.tearing_down = true;

        if self.parent_alive {
            let mut ids: Vec<WidgetId> = self.fields.keys().copied().collect();
            ids.sort_by_key(|id| id.as_u64());
            let any_focused = ids.iter().any(|id| {
                self.fields
                    .get(id)
                    .is_some_and(|rec| rec.focused || self.backend.is_focused(rec.handle))
            });
            if any_focused {
                self.backend.focus_parent();
            }
            for id in ids {
                if let Some(rec) = self.fields.remove(&id) {
                    self.handle_to_widget.remove(&rec.handle);
                    self.control_ids.release(rec.control_id);
                    self.backend.destroy_edit(rec.handle);
                }
            }
            if self.subclass_installed {
                self.backend.remove_subclass();
                self.subclass_installed = false;
            }
        } else {
            self.fields.clear();
            self.handle_to_widget.clear();
            self.subclass_installed = false;
        }
    }
}

impl<B: Win32Backend> NativeViewHost for Win32HostCore<B> {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        if self.fields.contains_key(&id) {
            self.destroy(id);
        }
        let Ok(control_id) = self.control_ids.allocate() else {
            return;
        };
        let rect = logical_to_win32_rect(frame, self.scale_factor);
        let value_utf16 = encode_utf16_null(value);
        let placeholder_utf16 = encode_utf16_null(placeholder);
        let created = {
            let mut guard = EchoSuppressionGuard::new(&mut self.backend);
            guard
                .backend_mut()
                .create_edit(control_id, rect, &value_utf16, &placeholder_utf16)
        };
        match created {
            Ok(handle) => {
                self.handle_to_widget.insert(handle, id);
                self.fields.insert(
                    id,
                    Win32FieldRecord {
                        handle,
                        control_id,
                        logical_frame: frame,
                        last_text: value.to_string(),
                        focused: false,
                    },
                );
            }
            Err(_) => {
                self.control_ids.release(control_id);
            }
        }
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        if let Some(record) = self.fields.get_mut(&id) {
            record.logical_frame = frame;
            let rect = logical_to_win32_rect(frame, self.scale_factor);
            self.backend.move_edit(record.handle, rect);
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        let Some(handle) = self.fields.get_mut(&id).map(|record| {
            record.last_text = value.to_string();
            record.handle
        }) else {
            return;
        };
        let encoded = encode_utf16_null(value);
        let mut guard = EchoSuppressionGuard::new(&mut self.backend);
        guard.backend_mut().set_edit_text(handle, &encoded);
    }

    fn blur(&mut self, id: WidgetId) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        if let Some(record) = self.fields.get_mut(&id) {
            let should_focus_parent = record.focused || self.backend.is_focused(record.handle);
            record.focused = false;
            if should_focus_parent {
                self.backend.focus_parent();
            }
        }
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        if let Some(record) = self.fields.get(&id) {
            self.backend.set_edit_visible(record.handle, visible);
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        let Some(record) = self.fields.remove(&id) else {
            return;
        };
        self.handle_to_widget.remove(&record.handle);
        self.control_ids.release(record.control_id);
        if !self.is_parent_alive() {
            return;
        }
        if record.focused || self.backend.is_focused(record.handle) {
            self.backend.focus_parent();
        }
        self.backend.destroy_edit(record.handle);
    }

    fn update_viewport(&mut self, _logical_size: Size<f32>, scale_factor: f32) {
        self.set_scale_factor(scale_factor);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        let raw_events = self.backend.drain_raw_events();
        let mut out = Vec::new();
        for event in raw_events {
            match event {
                Win32RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.subclass_installed = false;
                    self.fields.clear();
                    self.handle_to_widget.clear();
                }
                Win32RawEvent::Focused { handle } => {
                    if self.tearing_down || !self.parent_alive {
                        continue;
                    }
                    if let Some(&id) = self.handle_to_widget.get(&handle) {
                        if let Some(record) = self.fields.get_mut(&id) {
                            record.focused = true;
                            out.push(NativeIslandEvent::Focused { id });
                        }
                    }
                }
                Win32RawEvent::Blurred { handle } => {
                    if self.tearing_down || !self.parent_alive {
                        continue;
                    }
                    if let Some(&id) = self.handle_to_widget.get(&handle) {
                        if let Some(record) = self.fields.get_mut(&id) {
                            record.focused = false;
                            out.push(NativeIslandEvent::Blurred { id });
                        }
                    }
                }
                Win32RawEvent::TextChanged { handle } => {
                    if self.tearing_down || !self.parent_alive {
                        continue;
                    }
                    if let Some(&id) = self.handle_to_widget.get(&handle) {
                        let utf16 = self.backend.get_edit_text(handle);
                        let text = decode_utf16_slice(&utf16);
                        if let Some(record) = self.fields.get_mut(&id) {
                            if record.last_text != text {
                                record.last_text = text.clone();
                                out.push(NativeIslandEvent::TextChanged { id, value: text });
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::full_native()
    }
}

impl<B: Win32Backend> Drop for Win32HostCore<B> {
    fn drop(&mut self) {
        self.teardown();
    }
}
