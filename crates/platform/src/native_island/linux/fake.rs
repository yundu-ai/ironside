//! Deterministic offline X11 backend test double shared by unit and integration tests.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::{NativeIslandError, NativeViewKind};
use super::model::{X11Backend, X11KeyInput, X11RawEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeX11Op {
    CreateWindow(u32, (i16, i16, u16, u16)),
    CreateCustomWindow(u32, (i16, i16, u16, u16), bool),
    ConfigureWindow(u32, (i16, i16, u16, u16)),
    Redraw(u32, String, usize, bool),
    SetVisible(u32, bool),
    FocusWindow(u32),
    FocusParent,
    DestroyWindow(u32),
    Flush,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakeX11Window {
    pub id: u32,
    pub rect: (i16, i16, u16, u16),
    pub drawn_text: String,
    pub drawn_placeholder: String,
    pub caret: usize,
    pub focused: bool,
    pub visible: bool,
    pub custom_kind: Option<NativeViewKind>,
}

#[derive(Debug, Default)]
pub struct FakeX11State {
    pub next_window_id: u32,
    pub windows: HashMap<u32, FakeX11Window>,
    pub focused_window: Option<u32>,
    pub parent_focus_calls: usize,
    pub flush_calls: usize,
    pub ops: Vec<FakeX11Op>,
    pub raw_events: Vec<X11RawEvent<u32>>,
}

/// Offline test double simulating X11 child windows, custom containers, focus routing, redraws, and destroy events.
#[derive(Debug, Clone)]
pub struct FakeX11Backend {
    state: Rc<RefCell<FakeX11State>>,
}

impl Default for FakeX11Backend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeX11Backend {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FakeX11State {
                next_window_id: 100,
                ..FakeX11State::default()
            })),
        }
    }

    pub fn state(&self) -> Rc<RefCell<FakeX11State>> {
        Rc::clone(&self.state)
    }

    pub fn push_event(&self, event: X11RawEvent<u32>) {
        self.state.borrow_mut().raw_events.push(event);
    }

    pub fn simulate_button_press(&self, window: u32) {
        self.push_event(X11RawEvent::ButtonPress { window });
    }

    pub fn simulate_key_press(&self, window: u32, input: X11KeyInput) {
        self.push_event(X11RawEvent::KeyPress { window, input });
    }

    pub fn simulate_destroy_notify(&self, window: u32) {
        let mut s = self.state.borrow_mut();
        s.windows.remove(&window);
        if s.focused_window == Some(window) {
            s.focused_window = None;
        }
        s.raw_events.push(X11RawEvent::DestroyNotify { window });
    }

    pub fn simulate_parent_destroyed(&self) {
        let mut s = self.state.borrow_mut();
        s.windows.clear();
        s.focused_window = None;
        s.raw_events.push(X11RawEvent::ParentDestroyed);
    }
}

impl X11Backend for FakeX11Backend {
    type WindowId = u32;

    fn create_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
    ) -> Result<Self::WindowId, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let id = s.next_window_id;
        s.next_window_id += 1;
        s.windows.insert(
            id,
            FakeX11Window {
                id,
                rect,
                drawn_text: String::new(),
                drawn_placeholder: String::new(),
                caret: 0,
                focused: false,
                visible: true,
                custom_kind: None,
            },
        );
        s.ops.push(FakeX11Op::CreateWindow(id, rect));
        Ok(id)
    }

    fn create_custom_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
        visible: bool,
        kind: &NativeViewKind,
    ) -> Result<Self::WindowId, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let id = s.next_window_id;
        s.next_window_id += 1;
        s.windows.insert(
            id,
            FakeX11Window {
                id,
                rect,
                drawn_text: String::new(),
                drawn_placeholder: String::new(),
                caret: 0,
                focused: false,
                visible,
                custom_kind: Some(kind.clone()),
            },
        );
        s.ops.push(FakeX11Op::CreateCustomWindow(id, rect, visible));
        Ok(id)
    }

    fn configure_window(&mut self, window: Self::WindowId, rect: (i16, i16, u16, u16)) {
        let mut s = self.state.borrow_mut();
        if let Some(win) = s.windows.get_mut(&window) {
            win.rect = rect;
        }
        s.ops.push(FakeX11Op::ConfigureWindow(window, rect));
    }

    fn redraw_text(
        &mut self,
        window: Self::WindowId,
        text: &str,
        placeholder: &str,
        caret: usize,
        focused: bool,
    ) {
        let mut s = self.state.borrow_mut();
        if let Some(win) = s.windows.get_mut(&window) {
            win.drawn_text = text.to_string();
            win.drawn_placeholder = placeholder.to_string();
            win.caret = caret;
            win.focused = focused;
        }
        s.ops
            .push(FakeX11Op::Redraw(window, text.to_string(), caret, focused));
    }

    fn focus_window(&mut self, window: Self::WindowId) {
        let mut s = self.state.borrow_mut();
        s.focused_window = Some(window);
        s.ops.push(FakeX11Op::FocusWindow(window));
    }

    fn focus_parent(&mut self) {
        let mut s = self.state.borrow_mut();
        s.focused_window = None;
        s.parent_focus_calls += 1;
        s.ops.push(FakeX11Op::FocusParent);
    }

    fn set_window_visible(&mut self, window: Self::WindowId, visible: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(win) = s.windows.get_mut(&window) {
            win.visible = visible;
        }
        s.ops.push(FakeX11Op::SetVisible(window, visible));
    }

    fn destroy_window(&mut self, window: Self::WindowId) {
        let mut s = self.state.borrow_mut();
        s.windows.remove(&window);
        if s.focused_window == Some(window) {
            s.focused_window = None;
        }
        s.ops.push(FakeX11Op::DestroyWindow(window));
    }

    fn flush(&mut self) {
        let mut s = self.state.borrow_mut();
        s.flush_calls += 1;
        s.ops.push(FakeX11Op::Flush);
    }

    fn poll_raw_events(&mut self) -> Vec<X11RawEvent<Self::WindowId>> {
        std::mem::take(&mut self.state.borrow_mut().raw_events)
    }
}
