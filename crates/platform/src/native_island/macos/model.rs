//! Pure-Rust macOS event-driven delegate state machine and custom `NSView` lifecycle coordinator.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::super::{
    NativeCustomViewState, NativeIslandCapability, NativeIslandError, NativeIslandEvent,
    NativeViewHost, NativeViewKind,
};
use super::backend::{EchoSuppressionGuard, sanitize_height};
pub use super::backend::{
    MacOsBackend, MacOsRawEvent, logical_to_cocoa_rect, logical_to_view_rect,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacOsViewSlot {
    TextField(WidgetId),
    CustomView(WidgetId),
}

#[derive(Debug, Clone)]
struct MacOsFieldRecord<H> {
    handle: H,
    frame: Rect<f32>,
    last_text: String,
    focused: bool,
}

#[derive(Debug, Clone)]
struct MacOsCustomViewRecord<H> {
    handle: H,
    kind: NativeViewKind,
    frame: Rect<f32>,
    visible: bool,
    focused: bool,
}

/// Pure-Rust macOS native view island state machine driving any [`MacOsBackend`].
pub struct MacOsHostCore<B: MacOsBackend> {
    backend: B,
    content_height: f32,
    fields: HashMap<WidgetId, MacOsFieldRecord<B::Handle>>,
    custom_views: HashMap<WidgetId, MacOsCustomViewRecord<B::Handle>>,
    handle_to_slot: HashMap<B::Handle, MacOsViewSlot>,
}

impl<B: MacOsBackend> MacOsHostCore<B> {
    pub fn new(backend: B, content_height: f32) -> Self {
        Self {
            backend,
            content_height: sanitize_height(content_height),
            fields: HashMap::new(),
            custom_views: HashMap::new(),
            handle_to_slot: HashMap::new(),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn content_height(&self) -> f32 {
        self.content_height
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

    pub fn set_wake_callback(&mut self, callback: impl Fn() + 'static) {
        self.backend.set_wake_callback(Rc::new(callback));
    }

    /// Updates logical content height for Cocoa Y-axis flipping and repositions all live views.
    pub fn set_content_height(&mut self, content_height: f32) {
        let next = sanitize_height(content_height);
        if (next - self.content_height).abs() <= f32::EPSILON {
            return;
        }
        self.content_height = next;

        let flipped = self.backend.is_parent_flipped();
        let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        field_ids.sort_by_key(|id| id.as_u64());
        for id in field_ids {
            if let Some(rec) = self.fields.get(&id) {
                let rect = logical_to_view_rect(rec.frame, self.content_height, flipped);
                self.backend.set_frame(rec.handle, rect);
            }
        }

        let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());
        for id in custom_ids {
            if let Some(rec) = self.custom_views.get(&id) {
                let rect = logical_to_view_rect(rec.frame, self.content_height, flipped);
                self.backend.set_frame(rec.handle, rect);
            }
        }
    }

    pub fn poll_texts(&self) -> Vec<(WidgetId, String)> {
        self.fields
            .iter()
            .map(|(&id, rec)| {
                let text = self
                    .backend
                    .get_text(rec.handle)
                    .unwrap_or_else(|| rec.last_text.clone());
                (id, text)
            })
            .collect()
    }

    pub fn is_field_focused(&self, id: WidgetId) -> bool {
        self.fields
            .get(&id)
            .is_some_and(|rec| self.backend.is_focused(rec.handle))
    }

    fn apply_focus_transition(
        &mut self,
        handle: B::Handle,
        focused: bool,
        focus_notified: &mut HashSet<WidgetId>,
        events: &mut Vec<NativeIslandEvent>,
    ) {
        let mut emit = |id, slot_focused: &mut bool| {
            focus_notified.insert(id);
            if *slot_focused != focused {
                *slot_focused = focused;
                events.push(if focused {
                    NativeIslandEvent::Focused { id }
                } else {
                    NativeIslandEvent::Blurred { id }
                });
            }
        };
        match self.handle_to_slot.get(&handle).copied() {
            Some(MacOsViewSlot::TextField(id)) => {
                if let Some(rec) = self.fields.get_mut(&id) {
                    emit(id, &mut rec.focused);
                }
            }
            Some(MacOsViewSlot::CustomView(id)) => {
                if let Some(rec) = self.custom_views.get_mut(&id) {
                    emit(id, &mut rec.focused);
                }
            }
            None => {}
        }
    }

    fn cleanup_all(&mut self) {
        let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        field_ids.sort_by_key(|id| id.as_u64());
        for id in field_ids {
            if let Some(rec) = self.fields.remove(&id) {
                self.handle_to_slot.remove(&rec.handle);
                if rec.focused || self.backend.is_focused(rec.handle) {
                    self.backend.blur(rec.handle);
                }
                self.backend.destroy_view(rec.handle);
            }
        }

        let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());
        for id in custom_ids {
            if let Some(rec) = self.custom_views.remove(&id) {
                self.handle_to_slot.remove(&rec.handle);
                if rec.focused || self.backend.is_focused(rec.handle) {
                    self.backend.blur(rec.handle);
                }
                self.backend.destroy_view(rec.handle);
            }
        }
    }
}

impl<B: MacOsBackend> NativeViewHost for MacOsHostCore<B> {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        if self.fields.contains_key(&id) {
            self.destroy(id);
        }
        let rect =
            logical_to_view_rect(frame, self.content_height, self.backend.is_parent_flipped());
        let created = {
            let mut guard = EchoSuppressionGuard::new(&mut self.backend);
            guard
                .backend_mut()
                .create_text_field(rect, value, placeholder)
        };
        if let Ok(handle) = created {
            self.handle_to_slot
                .insert(handle, MacOsViewSlot::TextField(id));
            self.fields.insert(
                id,
                MacOsFieldRecord {
                    handle,
                    frame,
                    last_text: value.to_string(),
                    focused: false,
                },
            );
        }
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        let flipped = self.backend.is_parent_flipped();
        if let Some(rec) = self.fields.get_mut(&id) {
            rec.frame = frame;
            let rect = logical_to_view_rect(frame, self.content_height, flipped);
            self.backend.set_frame(rec.handle, rect);
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            rec.frame = frame;
            let rect = logical_to_view_rect(frame, self.content_height, flipped);
            self.backend.set_frame(rec.handle, rect);
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        let Some(handle) = self.fields.get_mut(&id).map(|rec| {
            rec.last_text = value.to_string();
            rec.handle
        }) else {
            return;
        };
        let mut guard = EchoSuppressionGuard::new(&mut self.backend);
        guard.backend_mut().set_text(handle, value);
    }

    fn blur(&mut self, id: WidgetId) {
        if let Some(rec) = self.fields.get_mut(&id) {
            rec.focused = false;
            self.backend.blur(rec.handle);
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            let should_blur = rec.focused || self.backend.is_focused(rec.handle);
            rec.focused = false;
            if should_blur {
                self.backend.blur(rec.handle);
            }
        }
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        if let Some(rec) = self.fields.get_mut(&id) {
            if !visible && (rec.focused || self.backend.is_focused(rec.handle)) {
                rec.focused = false;
                self.backend.blur(rec.handle);
            }
            self.backend.set_visible(rec.handle, visible);
            return;
        }
        if let Some(rec) = self.custom_views.get_mut(&id) {
            rec.visible = visible;
            if !visible && (rec.focused || self.backend.is_focused(rec.handle)) {
                rec.focused = false;
                self.backend.blur(rec.handle);
            }
            self.backend.set_visible(rec.handle, visible);
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        if let Some(rec) = self.fields.remove(&id) {
            self.handle_to_slot.remove(&rec.handle);
            if rec.focused || self.backend.is_focused(rec.handle) {
                self.backend.blur(rec.handle);
            }
            self.backend.destroy_view(rec.handle);
            return;
        }
        self.destroy_custom_view(id);
    }

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        if self.custom_views.contains_key(&state.id) {
            self.destroy_custom_view(state.id);
        }
        let rect = logical_to_view_rect(
            state.frame,
            self.content_height,
            self.backend.is_parent_flipped(),
        );
        let handle = self
            .backend
            .create_custom_view(rect, state.visible, &state.kind)?;
        self.handle_to_slot
            .insert(handle, MacOsViewSlot::CustomView(state.id));
        self.custom_views.insert(
            state.id,
            MacOsCustomViewRecord {
                handle,
                kind: state.kind.clone(),
                frame: state.frame,
                visible: state.visible,
                focused: false,
            },
        );
        Ok(())
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        let flipped = self.backend.is_parent_flipped();
        let Some(rec) = self.custom_views.get_mut(&id) else {
            return;
        };
        if rec.frame != frame {
            rec.frame = frame;
            let rect = logical_to_view_rect(frame, self.content_height, flipped);
            self.backend.set_frame(rec.handle, rect);
        }
        if rec.visible != visible {
            rec.visible = visible;
            if !visible && (rec.focused || self.backend.is_focused(rec.handle)) {
                rec.focused = false;
                self.backend.blur(rec.handle);
            }
            self.backend.set_visible(rec.handle, visible);
        }
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        let Some(rec) = self.custom_views.remove(&id) else {
            return;
        };
        self.handle_to_slot.remove(&rec.handle);
        if rec.focused || self.backend.is_focused(rec.handle) {
            self.backend.blur(rec.handle);
        }
        self.backend.destroy_view(rec.handle);
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, _scale_factor: f32) {
        self.set_content_height(logical_size.height);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        let delegate_events = self.backend.drain_delegate_events();
        let mut events = Vec::new();
        let mut focus_notified: HashSet<WidgetId> = HashSet::new();
        let mut text_notified: HashSet<WidgetId> = HashSet::new();

        for raw in delegate_events {
            match raw {
                MacOsRawEvent::DidBeginEditing { handle } | MacOsRawEvent::Focused { handle } => {
                    self.apply_focus_transition(handle, true, &mut focus_notified, &mut events);
                }
                MacOsRawEvent::Blurred { handle } => {
                    self.apply_focus_transition(handle, false, &mut focus_notified, &mut events);
                }
                MacOsRawEvent::DidChangeText { handle, text } => {
                    if let Some(MacOsViewSlot::TextField(id)) =
                        self.handle_to_slot.get(&handle).copied()
                        && let Some(rec) = self.fields.get_mut(&id)
                    {
                        text_notified.insert(id);
                        if rec.last_text != text {
                            rec.last_text = text.clone();
                            events.push(NativeIslandEvent::TextChanged { id, value: text });
                        }
                    }
                }
                MacOsRawEvent::DidEndEditing { handle, final_text } => {
                    if let Some(MacOsViewSlot::TextField(id)) =
                        self.handle_to_slot.get(&handle).copied()
                        && let Some(rec) = self.fields.get_mut(&id)
                    {
                        focus_notified.insert(id);
                        text_notified.insert(id);
                        if let Some(text) = final_text
                            && rec.last_text != text
                        {
                            rec.last_text = text.clone();
                            events.push(NativeIslandEvent::TextChanged { id, value: text });
                        }
                        if rec.focused {
                            rec.focused = false;
                            events.push(NativeIslandEvent::Blurred { id });
                        }
                    }
                }
            }
        }

        // Fallback reconciliation for firstResponder changes before first keystroke or offline tests
        // where AppKit delegate notifications are not driven by a live run loop.
        let mut fallback_emitted = false;
        let mut ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            if let Some(rec) = self.fields.get_mut(&id) {
                if !focus_notified.contains(&id) {
                    let focused_now = self.backend.is_focused(rec.handle);
                    if focused_now != rec.focused {
                        rec.focused = focused_now;
                        events.push(if focused_now {
                            NativeIslandEvent::Focused { id }
                        } else {
                            NativeIslandEvent::Blurred { id }
                        });
                        fallback_emitted = true;
                    }
                }
                if !text_notified.contains(&id)
                    && let Some(current_text) = self.backend.get_text(rec.handle)
                    && rec.last_text != current_text
                {
                    rec.last_text = current_text.clone();
                    events.push(NativeIslandEvent::TextChanged {
                        id,
                        value: current_text,
                    });
                    fallback_emitted = true;
                }
            }
        }

        if fallback_emitted {
            self.backend.trigger_wake();
        }
        events
    }

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::full_native()
    }
}

impl<B: MacOsBackend> Drop for MacOsHostCore<B> {
    fn drop(&mut self) {
        self.cleanup_all();
    }
}
