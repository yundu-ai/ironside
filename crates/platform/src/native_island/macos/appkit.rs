//! Real macOS AppKit `NSView` / `NSTextField` backend and [`MacOsNativeViewHost`] facade.

use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSTextField, NSTextFieldDelegate, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::super::{
    NativeControlState, NativeCustomViewState, NativeIslandCapability, NativeIslandError,
    NativeIslandEvent, NativeViewHost, NativeViewKind,
};
use super::delegate::{MacOsFieldDelegate, MacOsSharedEvents, read_field_text};
use super::model::{MacOsBackend, MacOsHostCore, MacOsRawEvent};

fn to_ns_rect(rect: (f64, f64, f64, f64)) -> NSRect {
    NSRect::new(NSPoint::new(rect.0, rect.1), NSSize::new(rect.2, rect.3))
}

struct AppKitTextField {
    field: Retained<NSTextField>,
    _delegate: Retained<MacOsFieldDelegate>,
}

/// Real AppKit backend attaching `NSTextField` and container `NSView` subviews to a parent `NSView`.
pub(super) struct RealMacOsBackend {
    parent_view_ptr: *mut c_void,
    next_handle: usize,
    text_fields: HashMap<usize, AppKitTextField>,
    custom_views: HashMap<usize, Retained<NSView>>,
    events: Rc<MacOsSharedEvents>,
}

impl RealMacOsBackend {
    /// # Safety
    /// Must be called on the main thread, and `parent_view_ptr` must remain a valid `NSView`
    /// pointer for the lifetime of this backend.
    #[allow(unsafe_code)]
    unsafe fn new(parent_view_ptr: *mut c_void) -> Self {
        Self {
            parent_view_ptr,
            next_handle: 1,
            text_fields: HashMap::new(),
            custom_views: HashMap::new(),
            events: Rc::new(MacOsSharedEvents::new()),
        }
    }

    fn custom_view_ptr(&self, handle: usize) -> Option<*mut c_void> {
        self.custom_views
            .get(&handle)
            .map(|view| Retained::as_ptr(view).cast::<c_void>() as *mut c_void)
    }

    fn allocate_handle(&mut self) -> usize {
        let handle = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        handle
    }

    fn require_parent_and_mtm(
        &self,
        op: &'static str,
    ) -> Result<MainThreadMarker, NativeIslandError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(NativeIslandError::PlatformCallFailed {
                op,
                detail: "AppKit native view island operations must run on the main thread".into(),
            });
        };
        if self.parent_view_ptr.is_null() {
            return Err(NativeIslandError::PlatformCallFailed {
                op,
                detail: "parent macOS NSView pointer is null".into(),
            });
        }
        Ok(mtm)
    }
}

impl MacOsBackend for RealMacOsBackend {
    type Handle = usize;

    #[allow(unsafe_code)]
    fn create_text_field(
        &mut self,
        rect: (f64, f64, f64, f64),
        value: &str,
        placeholder: &str,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mtm = self.require_parent_and_mtm("create_text_input")?;
        let handle = self.allocate_handle();
        let delegate = MacOsFieldDelegate::new(mtm, handle, Rc::clone(&self.events));

        // SAFETY: `require_parent_and_mtm` verified main-thread execution and a non-null parent
        // `NSView` whose lifetime is guaranteed by `MacOsNativeViewHost::new`.
        unsafe {
            let field = NSTextField::initWithFrame(mtm.alloc(), to_ns_rect(rect));
            field.setEditable(true);
            field.setSelectable(true);
            field.setBezeled(true);
            field.setDrawsBackground(true);
            field.setStringValue(&NSString::from_str(value));
            field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
            let proto: &ProtocolObject<dyn NSTextFieldDelegate> =
                ProtocolObject::from_ref(&*delegate);
            field.setDelegate(Some(proto));

            let parent_view: &NSView = &*(self.parent_view_ptr.cast::<NSView>());
            parent_view.addSubview(&field);
            self.text_fields.insert(
                handle,
                AppKitTextField {
                    field,
                    _delegate: delegate,
                },
            );
        }
        Ok(handle)
    }

    #[allow(unsafe_code)]
    fn create_custom_view(
        &mut self,
        rect: (f64, f64, f64, f64),
        visible: bool,
        _kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mtm = self.require_parent_and_mtm("create_custom_view")?;
        let handle = self.allocate_handle();

        // SAFETY: `require_parent_and_mtm` verified main-thread execution and a non-null parent
        // `NSView` whose lifetime is guaranteed by `MacOsNativeViewHost::new`.
        unsafe {
            let view = NSView::initWithFrame(mtm.alloc(), to_ns_rect(rect));
            view.setWantsLayer(true);
            view.setHidden(!visible);

            let parent_view: &NSView = &*(self.parent_view_ptr.cast::<NSView>());
            parent_view.addSubview(&view);
            self.custom_views.insert(handle, view);
        }
        Ok(handle)
    }

    fn set_frame(&mut self, handle: Self::Handle, rect: (f64, f64, f64, f64)) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let ns_rect = to_ns_rect(rect);
        if let Some(entry) = self.text_fields.get(&handle) {
            entry.field.setFrame(ns_rect);
        } else if let Some(view) = self.custom_views.get(&handle) {
            view.setFrame(ns_rect);
        }
    }

    fn set_text(&mut self, handle: Self::Handle, value: &str) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        if let Some(entry) = self.text_fields.get(&handle) {
            entry.field.setStringValue(&NSString::from_str(value));
        }
    }

    fn get_text(&self, handle: Self::Handle) -> Option<String> {
        MainThreadMarker::new()?;
        self.text_fields
            .get(&handle)
            .map(|entry| read_field_text(&entry.field))
    }

    fn is_focused(&self, handle: Self::Handle) -> bool {
        if MainThreadMarker::new().is_none() {
            return false;
        }
        if let Some(entry) = self.text_fields.get(&handle) {
            let field = &entry.field;
            let Some(window) = field.window() else {
                return false;
            };
            let Some(responder) = window.firstResponder() else {
                return false;
            };
            let resp_ptr = Retained::as_ptr(&responder).cast::<c_void>();
            let field_ptr = Retained::as_ptr(field).cast::<c_void>();
            if resp_ptr == field_ptr {
                return true;
            }
            if let Some(editor) = field.currentEditor() {
                let editor_ptr = Retained::as_ptr(&editor).cast::<c_void>();
                return resp_ptr == editor_ptr;
            }
            return false;
        }
        if let Some(view) = self.custom_views.get(&handle) {
            let Some(window) = view.window() else {
                return false;
            };
            let Some(responder) = window.firstResponder() else {
                return false;
            };
            let resp_ptr = Retained::as_ptr(&responder).cast::<c_void>();
            let view_ptr = Retained::as_ptr(view).cast::<c_void>();
            if resp_ptr == view_ptr {
                return true;
            }
            if let Ok(resp_view) = responder.downcast::<NSView>() {
                return resp_view.isDescendantOf(view);
            }
        }
        false
    }

    fn blur(&mut self, handle: Self::Handle) {
        if MainThreadMarker::new().is_none() || !self.is_focused(handle) {
            return;
        }
        if let Some(entry) = self.text_fields.get(&handle) {
            if let Some(window) = entry.field.window() {
                let _ = window.makeFirstResponder(None);
            }
        } else if let Some(view) = self.custom_views.get(&handle)
            && let Some(window) = view.window()
        {
            let _ = window.makeFirstResponder(None);
        }
    }

    fn set_visible(&mut self, handle: Self::Handle, visible: bool) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        if let Some(entry) = self.text_fields.get(&handle) {
            entry.field.setHidden(!visible);
        } else if let Some(view) = self.custom_views.get(&handle) {
            view.setHidden(!visible);
        }
    }

    #[allow(unsafe_code)]
    fn destroy_view(&mut self, handle: Self::Handle) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        if let Some(entry) = self.text_fields.remove(&handle) {
            // SAFETY: Clearing the weak delegate before removing and releasing `entry._delegate`
            // guarantees AppKit cannot dispatch notifications to a deallocated delegate.
            unsafe {
                entry.field.setDelegate(None);
            }
            entry.field.removeFromSuperview();
            return;
        }
        if let Some(view) = self.custom_views.remove(&handle) {
            view.removeFromSuperview();
        }
    }

    #[allow(unsafe_code)]
    fn is_parent_flipped(&self) -> bool {
        if MainThreadMarker::new().is_none() || self.parent_view_ptr.is_null() {
            return false;
        }
        // SAFETY: Main thread and non-null `NSView` lifetime guaranteed by `MacOsNativeViewHost::new`.
        unsafe { (&*(self.parent_view_ptr.cast::<NSView>())).isFlipped() }
    }

    fn drain_delegate_events(&mut self) -> Vec<MacOsRawEvent<Self::Handle>> {
        self.events.drain()
    }

    fn set_echo_suppressed(&mut self, suppressed: bool) {
        self.events.set_echo_suppressed(suppressed);
    }

    fn set_wake_callback(&mut self, callback: Rc<dyn Fn()>) {
        self.events.set_wake_callback(callback);
    }

    fn trigger_wake(&self) {
        self.events.trigger_wake();
    }
}

/// macOS [`NativeViewHost`] backed by delegate-driven `NSTextField` and container `NSView` subviews
/// attached to a parent `NSView`.
pub struct MacOsNativeViewHost {
    core: MacOsHostCore<RealMacOsBackend>,
    controls: super::controls::AppKitControlRegistry,
}

impl MacOsNativeViewHost {
    /// Binds to a window's content `NSView` pointer with its current logical height.
    ///
    /// # Safety
    /// Must be called on the main thread, and `parent_view_ptr` must remain a valid `NSView`
    /// pointer for the lifetime of this host.
    #[allow(unsafe_code)]
    pub unsafe fn new(parent_view_ptr: *mut c_void, content_height: f32) -> Self {
        let backend = unsafe { RealMacOsBackend::new(parent_view_ptr) };
        let controls =
            unsafe { super::controls::AppKitControlRegistry::new(parent_view_ptr, content_height) };
        Self {
            core: MacOsHostCore::new(backend, content_height),
            controls,
        }
    }

    /// Registers a wake callback notified immediately whenever AppKit delegate text/focus or
    /// native control events occur.
    pub fn set_wake_callback(&mut self, callback: impl Fn() + 'static) {
        let shared: Rc<dyn Fn()> = Rc::new(callback);
        let for_core = Rc::clone(&shared);
        self.core.set_wake_callback(move || for_core());
        self.controls.set_wake_callback(shared);
    }

    /// Updates the logical content height used as the reference for Cocoa Y-axis flipping
    /// and repositions live subviews to match the new coordinate origin.
    pub fn set_content_height(&mut self, content_height: f32) {
        self.core.set_content_height(content_height);
        self.controls.set_content_height(content_height);
    }

    pub fn poll_texts(&self) -> Vec<(WidgetId, String)> {
        self.core.poll_texts()
    }

    pub fn is_field_focused(&self, id: WidgetId) -> bool {
        self.core.is_field_focused(id)
    }

    pub fn custom_view_count(&self) -> usize {
        self.core.custom_view_count()
    }

    /// Returns the raw container `NSView*` for a live custom native view island so platform/plugin
    /// layers can mount native child views (Metal/AVPlayer/Map/etc.) inside the controlled bounds.
    pub fn custom_view_ptr(&self, id: WidgetId) -> Option<*mut c_void> {
        let handle = self.core.custom_view_handle(id)?;
        self.core.backend().custom_view_ptr(handle)
    }
}

impl NativeViewHost for MacOsNativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        self.core.create_text_input(id, frame, value, placeholder);
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        self.core.update_frame(id, frame);
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        self.core.update_text(id, value);
    }

    fn blur(&mut self, id: WidgetId) {
        self.core.blur(id);
        self.controls.blur(id);
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        self.core.set_visible(id, visible);
    }

    fn destroy(&mut self, id: WidgetId) {
        self.core.destroy(id);
    }

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        self.core.create_custom_view(state)
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        self.core.update_custom_view(id, frame, visible);
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        self.core.destroy_custom_view(id);
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.core.update_viewport(logical_size, scale_factor);
        self.controls.set_content_height(logical_size.height);
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        self.core.drain_events()
    }

    fn upsert_native_control(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        self.controls.upsert(state)
    }

    fn destroy_native_control(&mut self, id: WidgetId) {
        self.controls.destroy(id);
    }

    fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
        self.controls.drain_events()
    }

    fn capability(&self) -> NativeIslandCapability {
        self.core.capability()
    }
}
