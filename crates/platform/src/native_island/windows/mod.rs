//! Windows Win32 `EDIT` child-window native view island host and cross-platform state machine (ADR-0011).

pub mod fake;
#[cfg(target_os = "windows")]
mod ffi;
pub mod model;

#[cfg(test)]
mod tests;

pub use fake::{FakeWin32Backend, FakeWin32Edit, FakeWin32Op, FakeWin32State};
pub use model::{
    Win32Backend, Win32ControlIdAllocator, Win32HostCore, Win32RawEvent, decode_utf16_slice,
    encode_utf16_null, logical_to_win32_rect,
};

#[cfg(target_os = "windows")]
mod real_host {
    use ironside_core::geometry::{Rect, Size};
    use ironside_core::types::WidgetId;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::super::super::{
        NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeViewHost,
    };
    use super::ffi::RealWin32Backend;
    use super::model::Win32HostCore;

    /// Real Windows [`NativeViewHost`] backed by Win32 `EDIT` child windows on the parent `HWND`.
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

        fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
            self.core.update_viewport(logical_size, scale_factor);
        }

        fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
            self.core.drain_events()
        }

        fn capability(&self) -> NativeIslandCapability {
            self.core.capability()
        }
    }
}

#[cfg(target_os = "windows")]
pub use real_host::Win32NativeViewHost;
