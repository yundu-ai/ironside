//! Pure-Rust Win32 native view island lifecycle state machine (`EDIT` inputs, custom child
//! containers, and unified 6-class `.native()` controls).

use std::collections::HashMap;

use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;

use super::super::{
    NativeControlState, NativeCustomViewState, NativeIslandCapability, NativeIslandError,
    NativeIslandEvent, NativeViewHost, NativeViewKind,
};
use super::codec::{EchoSuppressionGuard, sanitize_scale};
pub use super::codec::{
    Win32Backend, Win32ControlClass, Win32ControlIdAllocator, Win32RawEvent, decode_utf16_slice,
    encode_utf16_null, logical_to_win32_rect,
};
use super::controls::Win32ControlRegistry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Win32ViewSlot {
    Edit(WidgetId),
    CustomView(WidgetId),
    Control(WidgetId),
}

#[derive(Debug, Clone)]
pub(super) struct Win32FieldRecord<H> {
    pub(super) handle: H,
    pub(super) control_id: u16,
    pub(super) logical_frame: Rect<f32>,
    pub(super) last_text: String,
    pub(super) focused: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Win32CustomViewRecord<H> {
    pub(super) handle: H,
    pub(super) control_id: u16,
    pub(super) kind: NativeViewKind,
    pub(super) logical_frame: Rect<f32>,
    pub(super) visible: bool,
    pub(super) focused: bool,
}

/// Pure-Rust Win32 native view island state machine driving any [`Win32Backend`].
pub struct Win32HostCore<B: Win32Backend> {
    pub(super) backend: B,
    pub(super) scale_factor: f32,
    pub(super) parent_alive: bool,
    pub(super) subclass_installed: bool,
    pub(super) tearing_down: bool,
    pub(super) control_ids: Win32ControlIdAllocator,
    pub(super) fields: HashMap<WidgetId, Win32FieldRecord<B::Handle>>,
    pub(super) custom_views: HashMap<WidgetId, Win32CustomViewRecord<B::Handle>>,
    pub(super) controls: Win32ControlRegistry<B::Handle>,
    pub(super) handle_to_slot: HashMap<B::Handle, Win32ViewSlot>,
    pub(super) pending_island_events: Vec<NativeIslandEvent>,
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
            custom_views: HashMap::new(),
            controls: Win32ControlRegistry::default(),
            handle_to_slot: HashMap::new(),
            pending_island_events: Vec::new(),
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

    pub fn custom_view_count(&self) -> usize {
        self.custom_views.len()
    }

    pub fn custom_view_handle(&self, id: WidgetId) -> Option<B::Handle> {
        self.custom_views.get(&id).map(|rec| rec.handle)
    }

    pub fn custom_view_kind(&self, id: WidgetId) -> Option<&NativeViewKind> {
        self.custom_views.get(&id).map(|rec| &rec.kind)
    }

    pub fn is_parent_alive(&self) -> bool {
        self.parent_alive && self.backend.is_parent_alive()
    }

    /// Updates `scale_factor` and immediately reflows all live child windows (`EDIT`, custom
    /// containers, and unified 6-class `.native()` controls).
    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        let next = sanitize_scale(scale_factor);
        if (next - self.scale_factor).abs() <= f32::EPSILON {
            return;
        }
        self.scale_factor = next;
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }

        let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        field_ids.sort_by_key(|id| id.as_u64());
        for id in field_ids {
            if let Some(record) = self.fields.get(&id) {
                let rect = logical_to_win32_rect(record.logical_frame, self.scale_factor);
                self.backend.move_edit(record.handle, rect);
            }
        }

        let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());
        for id in custom_ids {
            if let Some(record) = self.custom_views.get(&id) {
                let rect = logical_to_win32_rect(record.logical_frame, self.scale_factor);
                self.backend.move_edit(record.handle, rect);
            }
        }

        self.reflow_controls();
    }

    pub(super) fn release_child_window(
        &mut self,
        handle: B::Handle,
        control_id: u16,
        focused: bool,
    ) {
        self.handle_to_slot.remove(&handle);
        self.control_ids.release(control_id);
        if !self.is_parent_alive() {
            return;
        }
        if focused || self.backend.is_focused(handle) {
            self.backend.focus_parent();
        }
        self.backend.destroy_edit(handle);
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
            let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
            field_ids.sort_by_key(|id| id.as_u64());
            let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
            custom_ids.sort_by_key(|id| id.as_u64());

            let any_field_focused = field_ids.iter().any(|id| {
                self.fields
                    .get(id)
                    .is_some_and(|rec| rec.focused || self.backend.is_focused(rec.handle))
            });
            let any_custom_focused = custom_ids.iter().any(|id| {
                self.custom_views
                    .get(id)
                    .is_some_and(|rec| rec.focused || self.backend.is_focused(rec.handle))
            });
            if any_field_focused || any_custom_focused || self.any_control_focused() {
                self.backend.focus_parent();
            }

            for id in field_ids {
                if let Some(rec) = self.fields.remove(&id) {
                    self.handle_to_slot.remove(&rec.handle);
                    self.control_ids.release(rec.control_id);
                    self.backend.destroy_edit(rec.handle);
                }
            }
            for id in custom_ids {
                if let Some(rec) = self.custom_views.remove(&id) {
                    self.handle_to_slot.remove(&rec.handle);
                    self.control_ids.release(rec.control_id);
                    self.backend.destroy_edit(rec.handle);
                }
            }
            self.teardown_controls();
            if self.subclass_installed {
                self.backend.remove_subclass();
                self.subclass_installed = false;
            }
        } else {
            self.fields.clear();
            self.custom_views.clear();
            self.controls.records.clear();
            self.handle_to_slot.clear();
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
                self.handle_to_slot.insert(handle, Win32ViewSlot::Edit(id));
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
            return;
        }
        if let Some(record) = self.custom_views.get_mut(&id) {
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
            return;
        }
        if let Some(record) = self.custom_views.get_mut(&id) {
            let should_focus_parent = record.focused || self.backend.is_focused(record.handle);
            record.focused = false;
            if should_focus_parent {
                self.backend.focus_parent();
            }
            return;
        }
        let _ = self.blur_control(id);
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        if let Some(record) = self.fields.get_mut(&id) {
            if !visible && (record.focused || self.backend.is_focused(record.handle)) {
                record.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_edit_visible(record.handle, visible);
            return;
        }
        if let Some(record) = self.custom_views.get_mut(&id) {
            record.visible = visible;
            if !visible && (record.focused || self.backend.is_focused(record.handle)) {
                record.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_edit_visible(record.handle, visible);
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        if let Some(record) = self.fields.remove(&id) {
            self.release_child_window(record.handle, record.control_id, record.focused);
            return;
        }
        self.destroy_custom_view(id);
    }

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        if !self.is_parent_alive() || self.tearing_down {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "create_custom_view",
                detail: "parent Win32 HWND is no longer alive".into(),
            });
        }
        if self.custom_views.contains_key(&state.id) {
            self.destroy_custom_view(state.id);
        }
        let control_id = self.control_ids.allocate()?;
        let rect = logical_to_win32_rect(state.frame, self.scale_factor);
        match self
            .backend
            .create_custom_container(control_id, rect, state.visible, &state.kind)
        {
            Ok(handle) => {
                self.handle_to_slot
                    .insert(handle, Win32ViewSlot::CustomView(state.id));
                self.custom_views.insert(
                    state.id,
                    Win32CustomViewRecord {
                        handle,
                        control_id,
                        kind: state.kind.clone(),
                        logical_frame: state.frame,
                        visible: state.visible,
                        focused: false,
                    },
                );
                Ok(())
            }
            Err(err) => {
                self.control_ids.release(control_id);
                Err(err)
            }
        }
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        if !self.is_parent_alive() || self.tearing_down {
            return;
        }
        let Some(record) = self.custom_views.get_mut(&id) else {
            return;
        };
        if record.logical_frame != frame {
            record.logical_frame = frame;
            let rect = logical_to_win32_rect(frame, self.scale_factor);
            self.backend.move_edit(record.handle, rect);
        }
        if record.visible != visible {
            record.visible = visible;
            if !visible && (record.focused || self.backend.is_focused(record.handle)) {
                record.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_edit_visible(record.handle, visible);
        }
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        if let Some(record) = self.custom_views.remove(&id) {
            self.release_child_window(record.handle, record.control_id, record.focused);
        }
    }

    fn update_viewport(&mut self, _logical_size: Size<f32>, scale_factor: f32) {
        self.set_scale_factor(scale_factor);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        self.pump_raw_events();
        std::mem::take(&mut self.pending_island_events)
    }

    fn upsert_native_control(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        self.upsert_native_control_inner(state)
    }

    fn destroy_native_control(&mut self, id: WidgetId) {
        self.destroy_native_control_inner(id);
    }

    fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
        self.pump_raw_events();
        std::mem::take(&mut self.controls.pending_events)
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
