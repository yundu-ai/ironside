//! macOS AppKit host registry for all 6 unified `.native()` controls (ADR-0041):
//! `NSTextField`/`NSSecureTextField`, numeric `NSTextField`, `NSScrollView`+`NSTextView`,
//! `NSDatePicker`, `NSPopUpButton`, and `NSSwitch`.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use ironside_core::native_control::{KeyboardKind, NativeControlEvent, NativeControlKind};
use ironside_core::types::WidgetId;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSControlStateValueOn, NSView};
use objc2_foundation::{NSCalendar, NSCalendarUnit};

use super::super::{NativeControlState, NativeIslandError};
use super::control_views::{
    HostedAppKitView, LiveControlEntry, create_appkit_view, to_ns_rect, update_control_props,
};
use super::delegate::{MacOsControlObserver, WakeSlot, read_field_text};
use super::model::logical_to_view_rect;

/// Manages real AppKit subviews for unified `.native()` controls attached to a parent `NSView`.
pub(super) struct AppKitControlRegistry {
    parent_view_ptr: *mut c_void,
    content_height: f32,
    controls: HashMap<WidgetId, LiveControlEntry>,
    wake: WakeSlot,
    observer: Option<Retained<MacOsControlObserver>>,
}

impl AppKitControlRegistry {
    pub(super) unsafe fn new(parent_view_ptr: *mut c_void, content_height: f32) -> Self {
        Self {
            parent_view_ptr,
            content_height: content_height.max(0.0),
            controls: HashMap::new(),
            wake: Rc::new(RefCell::new(None)),
            observer: None,
        }
    }

    pub(super) fn set_wake_callback(&mut self, callback: Rc<dyn Fn()>) {
        *self.wake.borrow_mut() = Some(callback);
    }

    fn ensure_observer(&mut self, mtm: MainThreadMarker) -> Retained<MacOsControlObserver> {
        self.observer
            .get_or_insert_with(|| MacOsControlObserver::new(mtm, Rc::clone(&self.wake)))
            .clone()
    }

    fn parent_is_flipped(&self) -> bool {
        self.parent_view().is_ok_and(NSView::isFlipped)
    }

    pub(super) fn set_content_height(&mut self, height: f32) {
        self.content_height = height.max(0.0);
        if MainThreadMarker::new().is_none() {
            return;
        }
        let flipped = self.parent_is_flipped();
        if flipped {
            return;
        }
        for entry in self.controls.values() {
            let view_rect = to_ns_rect(logical_to_view_rect(
                entry.logical_frame,
                self.content_height,
                false,
            ));
            entry.view.as_ns_view().setFrame(view_rect);
        }
    }

    pub(super) fn blur(&mut self, id: WidgetId) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let Some(entry) = self.controls.get_mut(&id) else {
            return;
        };
        if is_control_focused(&entry.view)
            && let Some(window) = entry.view.as_ns_view().window()
        {
            let _ = window.makeFirstResponder(None);
        }
        entry.last_focused = false;
    }

    pub(super) fn upsert(&mut self, state: &NativeControlState) -> Result<(), NativeIslandError> {
        let mtm = self.main_thread_marker()?;
        if self.parent_view_ptr.is_null() {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "appkit_control_registry",
                detail: "parent NSView pointer is null".into(),
            });
        }
        let flipped = self.parent_is_flipped();
        let kind_tag = state.descriptor.kind.discriminant_name();
        let view_rect = to_ns_rect(logical_to_view_rect(
            state.frame,
            self.content_height,
            flipped,
        ));

        let needs_recreate = self.controls.get(&state.id).is_some_and(|e| {
            e.kind_tag != kind_tag
                || matches!(
                    (&e.view, &state.descriptor.kind),
                    (
                        HostedAppKitView::TextField { is_password, .. },
                        NativeControlKind::TextInput { keyboard, .. }
                    ) if *is_password != (*keyboard == KeyboardKind::Password)
                )
        });
        if needs_recreate {
            self.destroy(state.id);
        }

        if let Some(entry) = self.controls.get_mut(&state.id) {
            if !state.visible && is_control_focused(&entry.view) {
                if let Some(window) = entry.view.as_ns_view().window() {
                    let _ = window.makeFirstResponder(None);
                }
                entry.last_focused = false;
            }
            if entry.logical_frame != state.frame {
                entry.logical_frame = state.frame;
                entry.view.as_ns_view().setFrame(view_rect);
            }
            let ns_view = entry.view.as_ns_view();
            if ns_view.isHidden() == state.visible {
                ns_view.setHidden(!state.visible);
            }
            update_control_props(entry, state);
            return Ok(());
        }

        let observer = self.ensure_observer(mtm);
        let created = create_appkit_view(
            mtm,
            view_rect,
            &state.descriptor.kind,
            state.descriptor.is_dark,
            &observer,
        );
        let ns_view = created.as_ns_view();
        ns_view.setHidden(!state.visible);
        let parent = self.parent_view()?;
        parent.addSubview(ns_view);
        self.controls.insert(
            state.id,
            LiveControlEntry {
                kind_tag,
                view: created,
                logical_frame: state.frame,
                is_dark: state.descriptor.is_dark,
                revision: state.descriptor.sync_revision,
                last_focused: false,
            },
        );
        Ok(())
    }

    pub(super) fn destroy(&mut self, id: WidgetId) {
        if MainThreadMarker::new().is_none() {
            self.controls.remove(&id);
            return;
        }
        if let Some(entry) = self.controls.remove(&id) {
            entry.view.detach_observer();
            if is_control_focused(&entry.view)
                && let Some(window) = entry.view.as_ns_view().window()
            {
                let _ = window.makeFirstResponder(None);
            }
            entry.view.as_ns_view().removeFromSuperview();
        }
    }

    pub(super) fn drain_events(&mut self) -> Vec<NativeControlEvent> {
        if MainThreadMarker::new().is_none() {
            return Vec::new();
        }
        let mut events = Vec::new();
        let mut ids: Vec<WidgetId> = self.controls.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());

        for id in ids {
            let Some(entry) = self.controls.get_mut(&id) else {
                continue;
            };
            let focused = is_control_focused(&entry.view);
            if focused != entry.last_focused {
                entry.last_focused = focused;
                events.push(if focused {
                    NativeControlEvent::Focused { widget_id: id }
                } else {
                    NativeControlEvent::Blurred { widget_id: id }
                });
            }
            match &mut entry.view {
                HostedAppKitView::TextField {
                    view, last_value, ..
                } => {
                    let cur = read_field_text(view);
                    if cur != *last_value {
                        *last_value = cur.clone();
                        entry.revision = entry.revision.saturating_add(1);
                        events.push(NativeControlEvent::TextChanged {
                            widget_id: id,
                            value: cur,
                            revision: entry.revision,
                        });
                    }
                }
                HostedAppKitView::NumberField {
                    view,
                    min,
                    max,
                    last_value,
                    ..
                } => {
                    if let Ok(parsed) = read_field_text(view).trim().parse::<f64>()
                        && parsed.is_finite()
                    {
                        let clamped = parsed.clamp(*min, *max);
                        if (clamped - *last_value).abs() > 1e-6 {
                            *last_value = clamped;
                            entry.revision = entry.revision.saturating_add(1);
                            events.push(NativeControlEvent::NumberChanged {
                                widget_id: id,
                                value: clamped,
                                revision: entry.revision,
                            });
                        }
                    }
                }
                HostedAppKitView::TextArea {
                    view, last_value, ..
                } => {
                    let cur = view.string().to_string();
                    if cur != *last_value {
                        *last_value = cur.clone();
                        entry.revision = entry.revision.saturating_add(1);
                        events.push(NativeControlEvent::TextChanged {
                            widget_id: id,
                            value: cur,
                            revision: entry.revision,
                        });
                    }
                }
                HostedAppKitView::DatePicker { view, last_ymd } => {
                    let date = view.dateValue();
                    let cal = NSCalendar::currentCalendar();
                    let units = NSCalendarUnit::Year
                        .union(NSCalendarUnit::Month)
                        .union(NSCalendarUnit::Day);
                    let comps = cal.components_fromDate(units, &date);
                    let ymd = (
                        comps.year() as i32,
                        comps.month().clamp(1, 12) as u8,
                        comps.day().clamp(1, 31) as u8,
                    );
                    if ymd != *last_ymd {
                        *last_ymd = ymd;
                        entry.revision = entry.revision.saturating_add(1);
                        events.push(NativeControlEvent::DateChanged {
                            widget_id: id,
                            year: ymd.0,
                            month: ymd.1,
                            day: ymd.2,
                            revision: entry.revision,
                        });
                    }
                }
                HostedAppKitView::Select {
                    view,
                    options,
                    last_value,
                } => {
                    let idx = view.indexOfSelectedItem();
                    if idx >= 0
                        && let Some(opt) = options.get(idx as usize)
                        && opt.value != *last_value
                    {
                        *last_value = opt.value.clone();
                        entry.revision = entry.revision.saturating_add(1);
                        events.push(NativeControlEvent::SelectionChanged {
                            widget_id: id,
                            value: opt.value.clone(),
                            revision: entry.revision,
                        });
                    }
                }
                HostedAppKitView::Switch { view, last_checked } => {
                    let is_on = view.state() == NSControlStateValueOn;
                    if is_on != *last_checked {
                        *last_checked = is_on;
                        entry.revision = entry.revision.saturating_add(1);
                        events.push(NativeControlEvent::SwitchToggled {
                            widget_id: id,
                            checked: is_on,
                            revision: entry.revision,
                        });
                    }
                }
            }
        }
        events
    }

    fn main_thread_marker(&self) -> Result<MainThreadMarker, NativeIslandError> {
        MainThreadMarker::new().ok_or_else(|| NativeIslandError::PlatformCallFailed {
            op: "appkit_control_registry",
            detail: "AppKit native controls must run on the macOS main thread".into(),
        })
    }

    fn parent_view(&self) -> Result<&NSView, NativeIslandError> {
        if self.parent_view_ptr.is_null() {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "appkit_control_registry",
                detail: "parent NSView pointer is null".into(),
            });
        }
        Ok(unsafe { &*(self.parent_view_ptr.cast::<NSView>()) })
    }
}

impl Drop for AppKitControlRegistry {
    fn drop(&mut self) {
        if MainThreadMarker::new().is_none() {
            self.controls.clear();
            return;
        }
        for (_, entry) in self.controls.drain() {
            entry.view.detach_observer();
            if is_control_focused(&entry.view)
                && let Some(window) = entry.view.as_ns_view().window()
            {
                let _ = window.makeFirstResponder(None);
            }
            entry.view.as_ns_view().removeFromSuperview();
        }
    }
}

fn is_control_focused(view: &HostedAppKitView) -> bool {
    let ns_view = view.as_ns_view();
    let Some(window) = ns_view.window() else {
        return false;
    };
    let Some(responder) = window.firstResponder() else {
        return false;
    };
    let resp_ptr = Retained::as_ptr(&responder).cast::<c_void>();
    let view_ptr = std::ptr::from_ref(ns_view).cast::<c_void>();
    if resp_ptr == view_ptr {
        return true;
    }
    match view {
        HostedAppKitView::TextField { view: field, .. }
        | HostedAppKitView::NumberField { view: field, .. } => {
            if let Some(editor) = field.currentEditor() {
                return resp_ptr == Retained::as_ptr(&editor).cast::<c_void>();
            }
            false
        }
        _ => responder
            .downcast::<NSView>()
            .is_ok_and(|rv| rv.isDescendantOf(ns_view)),
    }
}
