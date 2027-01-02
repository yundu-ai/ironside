//! Windows Win32 `EDIT`, custom child-container, and 6-class `.native()` control host
//! (ADR-0011 / ADR-0041).

mod codec;
pub mod controls;
mod events;
pub mod fake;
#[cfg(target_os = "windows")]
mod ffi;
pub mod model;
#[cfg(target_os = "windows")]
mod subclass;

#[cfg(test)]
mod tests;

pub use controls::{
    WIN32_BN_CLICKED, WIN32_BN_KILLFOCUS, WIN32_BN_SETFOCUS, WIN32_CBN_KILLFOCUS,
    WIN32_CBN_SELCHANGE, WIN32_CBN_SETFOCUS, WIN32_EN_CHANGE, WIN32_EN_KILLFOCUS,
    WIN32_EN_SETFOCUS, win32_class_for_kind,
};
pub use fake::{
    FakeWin32Backend, FakeWin32Control, FakeWin32CustomView, FakeWin32Edit, FakeWin32Op,
    FakeWin32State,
};
pub use model::{
    Win32Backend, Win32ControlClass, Win32ControlIdAllocator, Win32HostCore, Win32RawEvent,
    decode_utf16_slice, encode_utf16_null, logical_to_win32_rect,
};

#[cfg(target_os = "windows")]
mod real_host {
    use ironside_core::geometry::{Rect, Size};
    use ironside_core::native_control::NativeControlEvent;
    use ironside_core::types::WidgetId;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::super::super::{
        NativeControlState, NativeCustomViewState, NativeIslandCapability, NativeIslandError,
        NativeIslandEvent, NativeViewHost,
    };
    use super::ffi::RealWin32Backend;
    use super::model::Win32HostCore;

    /// Real Windows [`NativeViewHost`] backed by Win32 child windows (`EDIT`, `SysDateTimePick32`,
    /// `COMBOBOX`, `BUTTON`) on the parent `HWND`.
    pub struct Win32NativeViewHost {
        core: Win32HostCore<RealWin32Backend>,
    }

    impl Win32NativeViewHost {
        pub fn from_raw_handle(
            handle: RawWindowHandle,
            scale_factor: f32,
        ) -> Result<Self, NativeIslandError> {
            let backend = RealWin32Backend::from_raw_handle(handle)?;
            let core = Win32HostCore::new(backend, scale_factor)?;
            Ok(Self { core })
        }

        pub fn from_window_handle(
            window: &impl HasWindowHandle,
            scale_factor: f32,
        ) -> Result<Self, NativeIslandError> {
            let handle = window.window_handle().map_err(|err| {
                NativeIslandError::UnsupportedWindowHandle {
                    detail: format!("failed to query Win32 window handle: {err}"),
                }
            })?;
            Self::from_raw_handle(handle.as_raw(), scale_factor)
        }

        pub fn set_wake_callback(&mut self, callback: impl Fn() + 'static) {
            self.core.backend_mut().set_wake_callback(callback);
        }

        pub fn set_scale_factor(&mut self, scale_factor: f32) {
            self.core.set_scale_factor(scale_factor);
        }

        pub fn field_count(&self) -> usize {
            self.core.field_count()
        }

        pub fn custom_view_count(&self) -> usize {
            self.core.custom_view_count()
        }

        pub fn control_count(&self) -> usize {
            self.core.control_count()
        }

        /// Returns the raw child container `HWND` (as `usize`) for a live custom native view island.
        pub fn custom_view_hwnd(&self, id: WidgetId) -> Option<usize> {
            self.core.custom_view_handle(id).map(|h| h.as_usize())
        }
    }

    impl NativeViewHost for Win32NativeViewHost {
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
        }

        fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
            self.core.drain_events()
        }

        fn upsert_native_control(
            &mut self,
            state: &NativeControlState,
        ) -> Result<(), NativeIslandError> {
            self.core.upsert_native_control(state)
        }

        fn destroy_native_control(&mut self, id: WidgetId) {
            self.core.destroy_native_control(id);
        }

        fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
            self.core.drain_control_events()
        }

        fn capability(&self) -> NativeIslandCapability {
            self.core.capability()
        }
    }
}

#[cfg(target_os = "windows")]
pub use real_host::Win32NativeViewHost;
