//! macOS `NSView` / `NSTextField` native view island host layered above the GPU canvas.

use std::collections::HashMap;
use std::ffi::c_void;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;
use objc2::rc::Retained;
use objc2_app_kit::{NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::{NativeIslandCapability, NativeIslandEvent, NativeViewHost};

/// Converts a top-left logical rectangle into a Cocoa bottom-left (`isFlipped == false`) `NSView` point rectangle.
pub fn logical_to_cocoa_rect(rect: Rect<f32>, content_height: f32) -> (f64, f64, f64, f64) {
    let x = f64::from(rect.x.max(0.0));
    let w = f64::from(rect.width.max(0.0));
    let h = f64::from(rect.height.max(0.0));
    let y = f64::from((content_height - (rect.y + rect.height)).max(0.0));
    (x, y, w, h)
}

/// macOS [`NativeViewHost`] backed by `NSTextField` subviews attached to a parent `NSView`.
pub struct MacOsNativeViewHost {
    parent_view_ptr: *mut c_void,
    content_height: f32,
    views: HashMap<WidgetId, Retained<NSTextField>>,
    frames: HashMap<WidgetId, Rect<f32>>,
    last_texts: HashMap<WidgetId, String>,
    last_focused: HashMap<WidgetId, bool>,
}

impl MacOsNativeViewHost {
    /// Binds to a window's content `NSView` pointer with its current logical height.
    ///
    /// # Safety
    /// Must be called on the main thread, and `parent_view_ptr` must remain a valid `NSView`
    /// pointer for the lifetime of this host.
    #[allow(unsafe_code)]
    pub unsafe fn new(parent_view_ptr: *mut c_void, content_height: f32) -> Self {
        Self {
            parent_view_ptr,
            content_height: if content_height.is_finite() {
                content_height.max(0.0)
            } else {
                0.0
            },
            views: HashMap::new(),
            frames: HashMap::new(),
            last_texts: HashMap::new(),
            last_focused: HashMap::new(),
        }
    }

    /// Updates the logical content height used as the reference for Cocoa Y-axis flipping
    /// and repositions live subviews to match the new coordinate origin.
    pub fn set_content_height(&mut self, content_height: f32) {
        let next = if content_height.is_finite() {
            content_height.max(0.0)
        } else {
            0.0
        };
        if (next - self.content_height).abs() <= f32::EPSILON {
            return;
        }
        self.content_height = next;
        let updates: Vec<(WidgetId, Rect<f32>)> = self
            .frames
            .iter()
            .map(|(&id, &frame)| (id, frame))
            .collect();
        for (id, frame) in updates {
            if let Some(field) = self.views.get(&id) {
                field.setFrame(self.to_ns_rect(frame));
            }
        }
    }

    pub fn poll_texts(&self) -> Vec<(WidgetId, String)> {
        self.views
            .iter()
            .map(|(&id, field)| (id, field.stringValue().to_string()))
            .collect()
    }

    pub fn is_field_focused(&self, id: WidgetId) -> bool {
        let Some(field) = self.views.get(&id) else {
            return false;
        };
        let Some(window) = field.window() else {
            return false;
        };
        let Some(responder) = window.firstResponder() else {
            return false;
        };
        // AppKit sets the window's field editor (NSTextView) as firstResponder while editing an NSTextField.
        let resp_ptr = Retained::as_ptr(&responder).cast::<c_void>();
        let field_ptr = Retained::as_ptr(field).cast::<c_void>();
        if resp_ptr == field_ptr {
            return true;
        }
        if let Some(editor) = field.currentEditor() {
            let editor_ptr = Retained::as_ptr(&editor).cast::<c_void>();
            return resp_ptr == editor_ptr;
        }
        false
    }

    fn to_ns_rect(&self, frame: Rect<f32>) -> NSRect {
        let (x, y, w, h) = logical_to_cocoa_rect(frame, self.content_height);
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }
}

impl NativeViewHost for MacOsNativeViewHost {
    #[allow(unsafe_code)]
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if self.parent_view_ptr.is_null() {
            return;
        }
        if let Some(existing) = self.views.remove(&id) {
            existing.removeFromSuperview();
        }
        // SAFETY: Caller of `MacOsNativeViewHost::new` guarantees `parent_view_ptr` is a valid
        // main-thread `NSView` for the lifetime of this host, and `MainThreadMarker::new()`
        // verified main-thread execution.
        unsafe {
            let ns_rect = self.to_ns_rect(frame);
            let field = NSTextField::initWithFrame(mtm.alloc(), ns_rect);
            field.setEditable(true);
            field.setSelectable(true);
            field.setBezeled(true);
            field.setDrawsBackground(true);
            field.setStringValue(&NSString::from_str(value));
            field.setPlaceholderString(Some(&NSString::from_str(placeholder)));

            let parent_view: &NSView = &*(self.parent_view_ptr.cast::<NSView>());
            parent_view.addSubview(&field);
            self.views.insert(id, field);
            self.frames.insert(id, frame);
            self.last_texts.insert(id, value.to_string());
            self.last_focused.insert(id, false);
        }
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        self.frames.insert(id, frame);
        if let Some(field) = self.views.get(&id) {
            let ns_rect = self.to_ns_rect(frame);
            field.setFrame(ns_rect);
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        self.last_texts.insert(id, value.to_string());
        if let Some(field) = self.views.get(&id) {
            field.setStringValue(&NSString::from_str(value));
        }
    }

    fn blur(&mut self, id: WidgetId) {
        self.last_focused.insert(id, false);
        if let Some(field) = self.views.get(&id) {
            if let Some(window) = field.window() {
                let _ = window.makeFirstResponder(None);
            }
        }
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        if let Some(field) = self.views.get(&id) {
            field.setHidden(!visible);
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        self.frames.remove(&id);
        self.last_texts.remove(&id);
        self.last_focused.remove(&id);
        if let Some(field) = self.views.remove(&id) {
            field.removeFromSuperview();
        }
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, _scale_factor: f32) {
        self.set_content_height(logical_size.height);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        let mut ids: Vec<WidgetId> = self.views.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        let mut events = Vec::new();
        for id in ids {
            let focused_now = self.is_field_focused(id);
            let was_focused = self.last_focused.insert(id, focused_now).unwrap_or(false);
            if focused_now && !was_focused {
                events.push(NativeIslandEvent::Focused { id });
            } else if !focused_now && was_focused {
                events.push(NativeIslandEvent::Blurred { id });
            }

            if let Some(field) = self.views.get(&id) {
                let current_text = field.stringValue().to_string();
                let changed = self
                    .last_texts
                    .get(&id)
                    .map(|prev| prev != &current_text)
                    .unwrap_or(true);
                if changed {
                    self.last_texts.insert(id, current_text.clone());
                    events.push(NativeIslandEvent::TextChanged {
                        id,
                        value: current_text,
                    });
                }
            }
        }
        events
    }

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::full_native()
    }
}

impl Drop for MacOsNativeViewHost {
    fn drop(&mut self) {
        let mut ids: Vec<WidgetId> = self.views.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            if self.is_field_focused(id) {
                self.blur(id);
            }
            self.destroy(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_to_cocoa_rect_flips_y_axis_cleanly() {
        let (x, y, w, h) = logical_to_cocoa_rect(Rect::new(20.0, 50.0, 200.0, 36.0), 400.0);
        assert_eq!((x, y, w, h), (20.0, 314.0, 200.0, 36.0));
    }
}
