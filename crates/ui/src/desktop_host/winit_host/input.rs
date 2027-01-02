//! Per-window pointer, touch, keyboard, IME, external drop, and AccessKit input handlers.

use std::path::PathBuf;
use std::time::Duration;

use ironside_core::geometry::Point;
use ironside_engine::runtime::{
    DropPayload, DroppedFile, Event, ExternalDropKind, GestureEvent, GestureKind, ImeEventKind,
    Key, Modifiers as KeyModifiers, PointerButton, PointerEventKind, PointerType, ScrollDelta,
};
#[cfg(feature = "a11y-accesskit")]
use ironside_platform::{AccessKitAdapterEvent, from_accesskit_action};
use ironside_platform::{
    WindowController, classify_dropped_text, decode_uri_list, map_winit_mouse_button,
};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, Touch, TouchPhase};

use super::window_state::HostWindow;
use crate::desktop_host::extensions::map_cursor_icon;
use crate::desktop_host::{DesktopApp, map_winit_key_event};

/// Maps a `winit` touch phase into Ironside's unified pointer lifecycle kind.
pub(crate) fn map_winit_touch_phase(phase: TouchPhase) -> PointerEventKind {
    match phase {
        TouchPhase::Started => PointerEventKind::Down,
        TouchPhase::Moved => PointerEventKind::Move,
        TouchPhase::Ended => PointerEventKind::Up,
        TouchPhase::Cancelled => PointerEventKind::Cancel,
    }
}

/// Dispatches a physical-coordinate touch event into [`DesktopApp`] as [`PointerType::Touch`].
pub(crate) fn dispatch_touch_to_app(
    app: &mut DesktopApp,
    phase: TouchPhase,
    physical_x: f64,
    physical_y: f64,
    modifiers: KeyModifiers,
) -> bool {
    app.handle_physical_pointer(
        map_winit_touch_phase(phase),
        physical_x,
        physical_y,
        PointerButton::Left,
        PointerType::Touch,
        modifiers,
    )
}

/// Classifies a desktop file drop path, decoding `file://` or URL schemes via
/// [`decode_uri_list`] when a drag source delivers URI-formatted strings.
pub(crate) fn classify_desktop_drop_path(path: PathBuf, drop_handle: u64) -> DropPayload {
    if let Some(raw) = path.to_str()
        && let Some(payload) = decode_uri_list(raw, drop_handle)
    {
        return payload;
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    DropPayload::Files(vec![DroppedFile {
        name,
        path: Some(path),
        size: None,
        handle: drop_handle,
    }])
}

/// Classifies raw dropped UTF-8 text or `text/uri-list` payloads using platform drop parsers.
pub(crate) fn classify_desktop_drop_text(raw: &str, start_handle: u64) -> Option<DropPayload> {
    decode_uri_list(raw, start_handle).or_else(|| classify_dropped_text(raw))
}

/// Routes a classified [`DropPayload`] to [`DesktopApp`] at physical pixel coordinates.
pub(crate) fn dispatch_drop_payload_to_app(
    app: &mut DesktopApp,
    physical_pos: (f64, f64),
    payload: DropPayload,
    is_drop: bool,
) -> bool {
    let scale = app.scale_factor();
    let pos = (physical_pos.0 as f32 / scale, physical_pos.1 as f32 / scale);
    let kind = if is_drop {
        ExternalDropKind::Drop {
            payload,
            position: pos,
        }
    } else {
        ExternalDropKind::Hover {
            payload,
            position: pos,
        }
    };
    app.handle_external_drop(physical_pos.0, physical_pos.1, kind)
}

/// Dispatches a trackpad pinch gesture at physical cursor coordinates to the widget under cursor.
pub(crate) fn dispatch_pinch_gesture_to_app(
    app: &mut DesktopApp,
    physical_pos: (f64, f64),
    delta: f64,
    modifiers: KeyModifiers,
) -> bool {
    if !delta.is_finite() {
        return false;
    }
    let scale_factor = app.scale_factor();
    let center = (
        physical_pos.0 as f32 / scale_factor,
        physical_pos.1 as f32 / scale_factor,
    );
    let Some(widget_id) = app
        .runtime()
        .hit_test_with_overlays(app.layout(), Point::new(center.0, center.1))
    else {
        return false;
    };
    let delta_f32 = delta as f32;
    let scale = (1.0_f32 + delta_f32).max(0.01);
    let _ = app.runtime().dispatch_event(Event::Gesture(GestureEvent {
        widget_id,
        kind: GestureKind::Pinch {
            scale,
            delta: delta_f32,
            center,
        },
        modifiers,
    }));
    app.flush_external_updates()
}

/// Dispatches a trackpad rotation gesture (`delta_degrees`) at physical cursor coordinates to the
/// widget under cursor.
pub(crate) fn dispatch_rotation_gesture_to_app(
    app: &mut DesktopApp,
    physical_pos: (f64, f64),
    delta_degrees: f32,
    modifiers: KeyModifiers,
) -> bool {
    if !delta_degrees.is_finite() {
        return false;
    }
    let scale_factor = app.scale_factor();
    let center = (
        physical_pos.0 as f32 / scale_factor,
        physical_pos.1 as f32 / scale_factor,
    );
    let Some(widget_id) = app
        .runtime()
        .hit_test_with_overlays(app.layout(), Point::new(center.0, center.1))
    else {
        return false;
    };
    let _ = app.runtime().dispatch_event(Event::Gesture(GestureEvent {
        widget_id,
        kind: GestureKind::Rotate {
            angle_rad: delta_degrees.to_radians(),
            center,
        },
        modifiers,
    }));
    app.flush_external_updates()
}

/// Decodes and dispatches an AccessKit action request against any [`DesktopApp`] (kernel-backed
/// or standalone plain `Component` window).
#[cfg(feature = "a11y-accesskit")]
pub(crate) fn apply_accesskit_action(
    app: &mut DesktopApp,
    req: &ironside_platform::a11y::accesskit::ActionRequest,
) -> bool {
    // Ensure standalone `Component` windows have initialized their `SemanticKey -> WidgetId` map
    // before decoding inbound AccessKit actions.
    if app.current_a11y_tree().is_none() {
        let _ = app.take_a11y_update(true);
    }
    let tree = app.current_a11y_tree().cloned().or_else(|| app.a11y_tree());
    if let Some(tree) = tree
        && let Some(dto) = from_accesskit_action(req, &tree)
    {
        return app.dispatch_a11y_action(dto).is_ok();
    }
    false
}

impl HostWindow {
    fn blur_native_island_at(&mut self, physical_x: f64, physical_y: f64) {
        let Some(islands) = self.native_islands.as_mut() else {
            return;
        };
        let scale = self.app.scale_factor();
        let logical = Point::new((physical_x as f32) / scale, (physical_y as f32) / scale);
        let hit = self
            .app
            .runtime()
            .hit_test_with_overlays(self.app.layout(), logical);
        islands.on_gpu_pointer_down(hit);
    }

    pub(super) fn dispatch_file_drop(&mut self, path: PathBuf, is_drop: bool, drop_handle: u64) {
        let payload = classify_desktop_drop_path(path, drop_handle);
        let _ = self.dispatch_drop_payload(payload, is_drop);
    }

    pub(super) fn dispatch_drop_payload(&mut self, payload: DropPayload, is_drop: bool) -> bool {
        let changed =
            dispatch_drop_payload_to_app(&mut self.app, self.cursor_pos, payload, is_drop);
        if changed {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
        changed
    }

    pub(super) fn dispatch_text_drop(
        &mut self,
        raw: &str,
        is_drop: bool,
        start_handle: u64,
    ) -> bool {
        let Some(payload) = classify_desktop_drop_text(raw, start_handle) else {
            return false;
        };
        self.dispatch_drop_payload(payload, is_drop)
    }

    pub(super) fn handle_drop_cancelled(&mut self) {
        if self.app.handle_external_drop(
            self.cursor_pos.0,
            self.cursor_pos.1,
            ExternalDropKind::Cancel,
        ) {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_cursor_moved(
        &mut self,
        x: f64,
        y: f64,
        elapsed: Duration,
        modifiers: KeyModifiers,
    ) {
        self.cursor_pos = (x, y);
        let time_dirty = self.app.advance_time(elapsed);
        if self.app.handle_physical_pointer(
            PointerEventKind::Move,
            x,
            y,
            PointerButton::Left,
            PointerType::Mouse,
            modifiers,
        ) || time_dirty
        {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
        self.window
            .set_cursor(map_cursor_icon(self.app.cursor_shape()));
    }

    pub(super) fn handle_cursor_left(&mut self, modifiers: KeyModifiers) {
        if self.app.handle_physical_pointer(
            PointerEventKind::Leave,
            self.cursor_pos.0,
            self.cursor_pos.1,
            PointerButton::Left,
            PointerType::Mouse,
            modifiers,
        ) {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_mouse_input(
        &mut self,
        state: ElementState,
        button: MouseButton,
        elapsed: Duration,
        modifiers: KeyModifiers,
    ) {
        let Some(btn) = map_winit_mouse_button(button) else {
            return;
        };
        let time_dirty = self.app.advance_time(elapsed);
        let rt_btn = match btn {
            ironside_platform::PointerButton::Left => PointerButton::Left,
            ironside_platform::PointerButton::Middle => PointerButton::Middle,
            ironside_platform::PointerButton::Right => PointerButton::Right,
        };
        let kind = match state {
            ElementState::Pressed => {
                self.blur_native_island_at(self.cursor_pos.0, self.cursor_pos.1);
                PointerEventKind::Down
            }
            ElementState::Released => PointerEventKind::Up,
        };
        if self.app.handle_physical_pointer(
            kind,
            self.cursor_pos.0,
            self.cursor_pos.1,
            rt_btn,
            PointerType::Mouse,
            modifiers,
        ) || time_dirty
        {
            self.window.request_redraw();
        }
        self.sync_ime();
        self.sync_a11y_if_active();
    }

    pub(super) fn handle_touch(
        &mut self,
        touch: Touch,
        elapsed: Duration,
        modifiers: KeyModifiers,
    ) {
        self.cursor_pos = (touch.location.x, touch.location.y);
        let time_dirty = self.app.advance_time(elapsed);
        if touch.phase == TouchPhase::Started {
            self.blur_native_island_at(touch.location.x, touch.location.y);
        }
        let changed = dispatch_touch_to_app(
            &mut self.app,
            touch.phase,
            touch.location.x,
            touch.location.y,
            modifiers,
        ) || time_dirty;
        if changed {
            self.window.request_redraw();
        }
        if changed || touch.phase != TouchPhase::Moved {
            self.sync_ime();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_mouse_wheel(&mut self, delta: MouseScrollDelta, modifiers: KeyModifiers) {
        let mapped = match delta {
            MouseScrollDelta::LineDelta(x, y) => ScrollDelta::Lines(x, y),
            MouseScrollDelta::PixelDelta(pos) => {
                let scale = self.app.scale_factor();
                ScrollDelta::Pixels(pos.x as f32 / scale, pos.y as f32 / scale)
            }
        };
        if self
            .app
            .handle_physical_wheel(self.cursor_pos.0, self.cursor_pos.1, mapped, modifiers)
        {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_pinch_gesture(&mut self, delta: f64, modifiers: KeyModifiers) {
        if dispatch_pinch_gesture_to_app(&mut self.app, self.cursor_pos, delta, modifiers) {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_rotation_gesture(&mut self, delta_degrees: f32, modifiers: KeyModifiers) {
        if dispatch_rotation_gesture_to_app(
            &mut self.app,
            self.cursor_pos,
            delta_degrees,
            modifiers,
        ) {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn handle_ime(&mut self, ime: Ime) {
        let kind = match ime {
            Ime::Enabled => ImeEventKind::Enabled,
            Ime::Preedit(text, cursor) => ImeEventKind::Preedit { text, cursor },
            Ime::Commit(text) => ImeEventKind::Commit(text),
            Ime::Disabled => ImeEventKind::Disabled,
        };
        if self.app.handle_ime(kind) {
            self.window.request_redraw();
        }
        self.sync_ime();
        self.sync_a11y_if_active();
    }

    pub(super) fn handle_keyboard(&mut self, event: &KeyEvent, modifiers: KeyModifiers) {
        if self
            .native_islands
            .as_ref()
            .is_some_and(|islands| !islands.should_route_keyboard_to_runtime())
        {
            return;
        }
        let Some(key) = map_winit_key_event(event) else {
            return;
        };
        let is_escape = matches!(key, Key::Escape);
        let (dirty, handled) = self.app.handle_keyboard_with_handled(key, modifiers);
        if dirty {
            self.window.request_redraw();
        }
        if is_escape
            && !handled
            && (self.is_fullscreen || self.controller.is_fullscreen().unwrap_or(false))
        {
            self.is_fullscreen = true;
            self.set_fullscreen_and_notify(false);
        }
        self.sync_ime();
        self.sync_a11y_if_active();
    }

    #[cfg(feature = "a11y-accesskit")]
    pub(super) fn handle_accesskit_event(
        &mut self,
        ak_event: ironside_platform::a11y::accesskit_winit::Event,
    ) {
        let Some(adapter) = self.a11y_adapter.as_mut() else {
            return;
        };
        match adapter.handle_accesskit_event(ak_event) {
            AccessKitAdapterEvent::Activated => {
                adapter.update_if_active(|| self.app.take_a11y_update(true));
            }
            AccessKitAdapterEvent::Deactivated => {
                self.app.reset_a11y_baseline();
            }
            AccessKitAdapterEvent::Action(req) => {
                let _ = apply_accesskit_action(&mut self.app, &req);
                if self.app.needs_redraw() {
                    self.window.request_redraw();
                }
                adapter.update_if_active(|| self.app.take_a11y_update(false));
                self.sync_ime();
            }
        }
    }
}
