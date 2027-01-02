//! Deterministic offline macOS backend test double for delegate-driven events and custom `NSView` islands.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::{NativeIslandError, NativeViewKind};
use super::model::{MacOsBackend, MacOsRawEvent};

#[derive(Debug, Clone, PartialEq)]
pub enum FakeMacOsOp {
    CreateTextField(usize, (f64, f64, f64, f64)),
    CreateCustomView(usize, NativeViewKind, (f64, f64, f64, f64), bool),
    SetFrame(usize, (f64, f64, f64, f64)),
    SetText(usize, String),
    Blur(usize),
    SetVisible(usize, bool),
    DestroyView(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakeMacOsField {
    pub handle: usize,
    pub rect: (f64, f64, f64, f64),
    pub text: String,
    pub placeholder: String,
    pub visible: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakeMacOsCustomView {
    pub handle: usize,
    pub kind: NativeViewKind,
    pub rect: (f64, f64, f64, f64),
    pub visible: bool,
    pub focused: bool,
}

#[derive(Default)]
pub struct FakeMacOsState {
    pub next_handle: usize,
    pub fields: HashMap<usize, FakeMacOsField>,
    pub custom_views: HashMap<usize, FakeMacOsCustomView>,
    pub echo_suppressed: bool,
    pub suppressed_echo_count: usize,
    pub delegate_events: Vec<MacOsRawEvent<usize>>,
    pub ops: Vec<FakeMacOsOp>,
    pub wake_count: usize,
    wake_callback: Option<Rc<dyn Fn()>>,
}

/// Offline test double simulating macOS `NSTextFieldDelegate` callbacks and `NSView` custom containers.
#[derive(Clone)]
pub struct FakeMacOsBackend {
    state: Rc<RefCell<FakeMacOsState>>,
}

impl Default for FakeMacOsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMacOsBackend {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FakeMacOsState {
                next_handle: 1,
                ..FakeMacOsState::default()
            })),
        }
    }

    pub fn state(&self) -> Rc<RefCell<FakeMacOsState>> {
        Rc::clone(&self.state)
    }

    fn fire_wake(&self) {
        let cb = {
            let mut s = self.state.borrow_mut();
            s.wake_count += 1;
            s.wake_callback.clone()
        };
        if let Some(wake) = cb {
            wake();
        }
    }

    /// Simulates AppKit `controlTextDidBeginEditing:` delegate notification (enqueues + wakes immediately).
    pub fn simulate_delegate_begin_editing(&self, handle: usize) {
        {
            let mut s = self.state.borrow_mut();
            if let Some(field) = s.fields.get_mut(&handle) {
                field.focused = true;
            }
            s.delegate_events
                .push(MacOsRawEvent::DidBeginEditing { handle });
        }
        self.fire_wake();
    }

    /// Simulates AppKit `controlTextDidChange:` delegate notification (enqueues + wakes immediately).
    pub fn simulate_delegate_text_change(&self, handle: usize, text: &str) {
        let should_wake = {
            let mut s = self.state.borrow_mut();
            if let Some(field) = s.fields.get_mut(&handle) {
                field.text = text.to_string();
            }
            if s.echo_suppressed {
                s.suppressed_echo_count += 1;
                false
            } else {
                s.delegate_events.push(MacOsRawEvent::DidChangeText {
                    handle,
                    text: text.to_string(),
                });
                true
            }
        };
        if should_wake {
            self.fire_wake();
        }
    }

    /// Simulates AppKit `controlTextDidEndEditing:` delegate notification (enqueues + wakes immediately).
    pub fn simulate_delegate_end_editing(&self, handle: usize, final_text: Option<&str>) {
        {
            let mut s = self.state.borrow_mut();
            if let Some(field) = s.fields.get_mut(&handle) {
                field.focused = false;
                if let Some(t) = final_text {
                    field.text = t.to_string();
                }
            }
            s.delegate_events.push(MacOsRawEvent::DidEndEditing {
                handle,
                final_text: final_text.map(ToString::to_string),
            });
        }
        self.fire_wake();
    }

    /// Mutates field focus/text directly without firing any AppKit delegate notification
    /// to verify offline fallback reconciliation in `drain_events`.
    pub fn simulate_offline_field_state(&self, handle: usize, focused: bool, text: &str) {
        let mut s = self.state.borrow_mut();
        if let Some(field) = s.fields.get_mut(&handle) {
            field.focused = focused;
            field.text = text.to_string();
        }
    }

    /// Simulates a custom `NSView` container gaining native responder focus.
    pub fn simulate_custom_focus(&self, handle: usize) {
        {
            let mut s = self.state.borrow_mut();
            if let Some(view) = s.custom_views.get_mut(&handle) {
                view.focused = true;
            }
            s.delegate_events.push(MacOsRawEvent::Focused { handle });
        }
        self.fire_wake();
    }

    /// Simulates a custom `NSView` container losing native responder focus.
    pub fn simulate_custom_blur(&self, handle: usize) {
        {
            let mut s = self.state.borrow_mut();
            if let Some(view) = s.custom_views.get_mut(&handle) {
                view.focused = false;
            }
            s.delegate_events.push(MacOsRawEvent::Blurred { handle });
        }
        self.fire_wake();
    }
}

impl MacOsBackend for FakeMacOsBackend {
    type Handle = usize;

    fn create_text_field(
        &mut self,
        rect: (f64, f64, f64, f64),
        value: &str,
        placeholder: &str,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let handle = s.next_handle;
        s.next_handle += 1;
        s.fields.insert(
            handle,
            FakeMacOsField {
                handle,
                rect,
                text: value.to_string(),
                placeholder: placeholder.to_string(),
                visible: true,
                focused: false,
            },
        );
        s.ops.push(FakeMacOsOp::CreateTextField(handle, rect));
        if s.echo_suppressed {
            s.suppressed_echo_count += 1;
        } else {
            s.delegate_events.push(MacOsRawEvent::DidChangeText {
                handle,
                text: value.to_string(),
            });
        }
        Ok(handle)
    }

    fn create_custom_view(
        &mut self,
        rect: (f64, f64, f64, f64),
        visible: bool,
        kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let handle = s.next_handle;
        s.next_handle += 1;
        s.custom_views.insert(
            handle,
            FakeMacOsCustomView {
                handle,
                kind: kind.clone(),
                rect,
                visible,
                focused: false,
            },
        );
        s.ops.push(FakeMacOsOp::CreateCustomView(
            handle,
            kind.clone(),
            rect,
            visible,
        ));
        Ok(handle)
    }

    fn set_frame(&mut self, handle: Self::Handle, rect: (f64, f64, f64, f64)) {
        let mut s = self.state.borrow_mut();
        if let Some(field) = s.fields.get_mut(&handle) {
            field.rect = rect;
        } else if let Some(view) = s.custom_views.get_mut(&handle) {
            view.rect = rect;
        }
        s.ops.push(FakeMacOsOp::SetFrame(handle, rect));
    }

    fn set_text(&mut self, handle: Self::Handle, value: &str) {
        let mut s = self.state.borrow_mut();
        if let Some(field) = s.fields.get_mut(&handle) {
            field.text = value.to_string();
        }
        s.ops.push(FakeMacOsOp::SetText(handle, value.to_string()));
        if s.echo_suppressed {
            s.suppressed_echo_count += 1;
        } else {
            s.delegate_events.push(MacOsRawEvent::DidChangeText {
                handle,
                text: value.to_string(),
            });
        }
    }

    fn get_text(&self, handle: Self::Handle) -> Option<String> {
        self.state
            .borrow()
            .fields
            .get(&handle)
            .map(|field| field.text.clone())
    }

    fn is_focused(&self, handle: Self::Handle) -> bool {
        let s = self.state.borrow();
        s.fields
            .get(&handle)
            .map(|f| f.focused)
            .or_else(|| s.custom_views.get(&handle).map(|v| v.focused))
            .unwrap_or(false)
    }

    fn blur(&mut self, handle: Self::Handle) {
        let mut s = self.state.borrow_mut();
        if let Some(field) = s.fields.get_mut(&handle) {
            field.focused = false;
        } else if let Some(view) = s.custom_views.get_mut(&handle) {
            view.focused = false;
        }
        s.ops.push(FakeMacOsOp::Blur(handle));
    }

    fn set_visible(&mut self, handle: Self::Handle, visible: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(field) = s.fields.get_mut(&handle) {
            field.visible = visible;
        } else if let Some(view) = s.custom_views.get_mut(&handle) {
            view.visible = visible;
        }
        s.ops.push(FakeMacOsOp::SetVisible(handle, visible));
    }

    fn destroy_view(&mut self, handle: Self::Handle) {
        let mut s = self.state.borrow_mut();
        s.fields.remove(&handle);
        s.custom_views.remove(&handle);
        s.ops.push(FakeMacOsOp::DestroyView(handle));
    }

    fn drain_delegate_events(&mut self) -> Vec<MacOsRawEvent<Self::Handle>> {
        std::mem::take(&mut self.state.borrow_mut().delegate_events)
    }

    fn set_echo_suppressed(&mut self, suppressed: bool) {
        self.state.borrow_mut().echo_suppressed = suppressed;
    }

    fn set_wake_callback(&mut self, callback: Rc<dyn Fn()>) {
        self.state.borrow_mut().wake_callback = Some(callback);
    }

    fn trigger_wake(&self) {
        self.fire_wake();
    }
}
