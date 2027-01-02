//! Pure-Rust X11 editing, custom child-container, and 6-class `.native()` control state machine.

use std::collections::HashMap;

use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;

use super::super::{
    NativeControlState, NativeCustomViewState, NativeIslandCapability, NativeIslandError,
    NativeIslandEvent, NativeViewHost, NativeViewKind,
};
pub use super::backend::{X11Backend, X11RawEvent};
use super::controls::X11ControlRegistry;
use super::input::sanitize_scale;
pub use super::input::{
    X11KeyInput, apply_key_input, encode_x11_char2b_pairs, logical_to_x11_rect, map_keysym_to_input,
};
pub use super::wayland::WaylandFallbackHost;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum X11WindowSlot {
    TextField(WidgetId),
    CustomView(WidgetId),
    Control(WidgetId),
}

#[derive(Debug, Clone)]
pub(super) struct X11FieldRecord<W> {
    pub(super) window: W,
    pub(super) logical_frame: Rect<f32>,
    pub(super) physical_rect: (i16, i16, u16, u16),
    pub(super) text: String,
    pub(super) placeholder: String,
    pub(super) caret: usize,
    pub(super) focused: bool,
}

#[derive(Debug, Clone)]
pub(super) struct X11CustomViewRecord<W> {
    pub(super) window: W,
    pub(super) kind: NativeViewKind,
    pub(super) logical_frame: Rect<f32>,
    pub(super) physical_rect: (i16, i16, u16, u16),
    pub(super) visible: bool,
    pub(super) focused: bool,
}

/// Pure-Rust X11 native view island state machine driving any [`X11Backend`].
pub struct X11HostCore<B: X11Backend> {
    pub(super) backend: B,
    pub(super) scale_factor: f32,
    pub(super) parent_alive: bool,
    pub(super) fields: HashMap<WidgetId, X11FieldRecord<B::WindowId>>,
    pub(super) custom_views: HashMap<WidgetId, X11CustomViewRecord<B::WindowId>>,
    pub(super) controls: X11ControlRegistry<B::WindowId>,
    pub(super) window_to_slot: HashMap<B::WindowId, X11WindowSlot>,
    pub(super) pending_events: Vec<X11RawEvent<B::WindowId>>,
    pub(super) pending_outbound: Vec<NativeIslandEvent>,
}

impl<B: X11Backend> X11HostCore<B> {
    pub fn new(backend: B, scale_factor: f32) -> Self {
        Self {
            backend,
            scale_factor: sanitize_scale(scale_factor),
            parent_alive: true,
            fields: HashMap::new(),
            custom_views: HashMap::new(),
            controls: X11ControlRegistry::default(),
            window_to_slot: HashMap::new(),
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

    pub fn custom_view_count(&self) -> usize {
        self.custom_views.len()
    }

    pub fn custom_view_window(&self, id: WidgetId) -> Option<B::WindowId> {
        self.custom_views.get(&id).map(|rec| rec.window)
    }

    pub fn custom_view_kind(&self, id: WidgetId) -> Option<&NativeViewKind> {
        self.custom_views.get(&id).map(|rec| &rec.kind)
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

        let mut dirty = false;
        let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        field_ids.sort_by_key(|id| id.as_u64());
        for id in field_ids {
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

        let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());
        for id in custom_ids {
            if let Some(rec) = self.custom_views.get_mut(&id) {
                let rect = logical_to_x11_rect(rec.logical_frame, self.scale_factor);
                if rect != rec.physical_rect {
                    rec.physical_rect = rect;
                    self.backend.configure_window(rec.window, rect);
                    dirty = true;
                }
            }
        }

        dirty |= self.reflow_controls();

        if dirty {
            self.backend.flush();
        }
    }

    pub(super) fn clear_all_maps(&mut self) {
        self.fields.clear();
        self.custom_views.clear();
        self.controls.records.clear();
        self.window_to_slot.clear();
    }

    pub(super) fn remove_destroyed_window(
        &mut self,
        window: B::WindowId,
        outbound: &mut Vec<NativeIslandEvent>,
    ) {
        match self.window_to_slot.remove(&window) {
            Some(X11WindowSlot::TextField(id)) => {
                if let Some(rec) = self.fields.remove(&id)
                    && rec.focused
                {
                    outbound.push(NativeIslandEvent::Blurred { id });
                }
            }
            Some(X11WindowSlot::CustomView(id)) => {
                if let Some(rec) = self.custom_views.remove(&id)
                    && rec.focused
                {
                    outbound.push(NativeIslandEvent::Blurred { id });
                }
            }
            Some(X11WindowSlot::Control(id)) => {
                self.handle_control_destroyed(id);
            }
            None => {}
        }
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
        self.window_to_slot
            .insert(window, X11WindowSlot::TextField(id));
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
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            rec.logical_frame = frame;
            let rect = logical_to_x11_rect(frame, self.scale_factor);
            if rect != rec.physical_rect {
                rec.physical_rect = rect;
                self.backend.configure_window(rec.window, rect);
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
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            if rec.focused {
                rec.focused = false;
                self.backend.focus_parent();
                self.backend.flush();
            }
            return;
        }
        let _ = self.blur_control(id);
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        if !self.parent_alive {
            return;
        }
        if let Some(rec) = self.fields.get_mut(&id) {
            if !visible && rec.focused {
                rec.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_window_visible(rec.window, visible);
            self.backend.flush();
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            rec.visible = visible;
            if !visible && rec.focused {
                rec.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_window_visible(rec.window, visible);
            self.backend.flush();
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        self.poll_destruction_events();
        if let Some(rec) = self.fields.remove(&id) {
            self.window_to_slot.remove(&rec.window);
            if !self.parent_alive {
                return;
            }
            if rec.focused {
                self.backend.focus_parent();
            }
            self.backend.destroy_window(rec.window);
            self.backend.flush();
            return;
        }
        self.destroy_custom_view(id);
    }

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        self.poll_destruction_events();
        if !self.parent_alive {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "create_custom_view",
                detail: "parent X11 window is no longer alive".into(),
            });
        }
        if self.custom_views.contains_key(&state.id) {
            self.destroy_custom_view(state.id);
        }
        let rect = logical_to_x11_rect(state.frame, self.scale_factor);
        let window = self
            .backend
            .create_custom_child_window(rect, state.visible, &state.kind)?;
        self.backend.flush();
        self.window_to_slot
            .insert(window, X11WindowSlot::CustomView(state.id));
        self.custom_views.insert(
            state.id,
            X11CustomViewRecord {
                window,
                kind: state.kind.clone(),
                logical_frame: state.frame,
                physical_rect: rect,
                visible: state.visible,
                focused: false,
            },
        );
        Ok(())
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        if !self.parent_alive {
            return;
        }
        let Some(rec) = self.custom_views.get_mut(&id) else {
            return;
        };
        let mut dirty = false;
        if rec.logical_frame != frame {
            rec.logical_frame = frame;
            let rect = logical_to_x11_rect(frame, self.scale_factor);
            if rect != rec.physical_rect {
                rec.physical_rect = rect;
                self.backend.configure_window(rec.window, rect);
                dirty = true;
            }
        }
        if rec.visible != visible {
            rec.visible = visible;
            if !visible && rec.focused {
                rec.focused = false;
                self.backend.focus_parent();
            }
            self.backend.set_window_visible(rec.window, visible);
            dirty = true;
        }
        if dirty {
            self.backend.flush();
        }
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        self.poll_destruction_events();
        let Some(rec) = self.custom_views.remove(&id) else {
            return;
        };
        self.window_to_slot.remove(&rec.window);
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
        self.pump_raw_events();
        std::mem::take(&mut self.pending_outbound)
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
        NativeIslandCapability::x11_child_window()
    }
}

impl<B: X11Backend> Drop for X11HostCore<B> {
    fn drop(&mut self) {
        self.cleanup_all();
    }
}
