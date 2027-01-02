//! Linux (X11 / Wayland) native view island host and cross-platform state machine
//! (ADR-0011 / ADR-0041).

mod backend;
pub mod controls;
mod events;
pub mod fake;
mod input;
pub mod model;
mod wayland;
#[cfg(target_os = "linux")]
mod x11_ffi;

#[cfg(test)]
mod tests;

use raw_window_handle::RawWindowHandle;

use super::NativeIslandError;

pub use fake::{FakeX11Backend, FakeX11Op, FakeX11State, FakeX11Window};
pub use model::{
    WaylandFallbackHost, X11Backend, X11HostCore, X11KeyInput, X11RawEvent, apply_key_input,
    encode_x11_char2b_pairs, logical_to_x11_rect, map_keysym_to_input,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxDisplayServer {
    X11,
    Wayland,
}

/// Detects the Linux display server protocol from a `raw-window-handle` 0.6 window handle.
pub fn detect_display_server(
    handle: RawWindowHandle,
) -> Result<LinuxDisplayServer, NativeIslandError> {
    match handle {
        RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_) => Ok(LinuxDisplayServer::X11),
        RawWindowHandle::Wayland(_) => Ok(LinuxDisplayServer::Wayland),
        _ => Err(NativeIslandError::UnsupportedWindowHandle {
            detail: "expected Xlib, Xcb, or Wayland window handle on Linux".into(),
        }),
    }
}

/// Extracts a parent X11 `Window` XID or returns structured Wayland/handle errors.
pub fn extract_x11_parent_window(handle: RawWindowHandle) -> Result<u32, NativeIslandError> {
    match handle {
        RawWindowHandle::Xlib(xlib) => u32::try_from(u128::from(xlib.window)).map_err(|_| {
            NativeIslandError::UnsupportedWindowHandle {
                detail: "Xlib window ID exceeds 32-bit XID range".into(),
            }
        }),
        RawWindowHandle::Xcb(xcb) => Ok(xcb.window.get()),
        RawWindowHandle::Wayland(_) => Err(NativeIslandError::UnsupportedOnWayland {
            detail: "Wayland does not support cross-client foreign native child-window embedding; use `attach_or_fallback` or GPU TextEditor".into(),
        }),
        _ => Err(NativeIslandError::UnsupportedWindowHandle {
            detail: "expected Xlib, Xcb, or Wayland window handle on Linux".into(),
        }),
    }
}

#[cfg(target_os = "linux")]
mod real_host {
    use ironside_core::geometry::{Rect, Size};
    use ironside_core::native_control::NativeControlEvent;
    use ironside_core::types::WidgetId;
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

    use super::super::super::{
        FallbackNativeViewHost, NativeControlState, NativeCustomViewState, NativeIslandCapability,
        NativeIslandError, NativeIslandEvent, NativeIslandUnsupportedReason, NativeViewHost,
    };
    use super::model::{WaylandFallbackHost, X11HostCore};
    use super::x11_ffi::RealX11Backend;
    use super::{LinuxDisplayServer, extract_x11_parent_window};

    enum LinuxHostInner {
        X11(Box<X11HostCore<RealX11Backend>>),
        WaylandFallback(WaylandFallbackHost),
        Fallback(FallbackNativeViewHost),
    }

    /// Linux [`NativeViewHost`] supporting real X11 child windows (`x11rb`) and explicit Wayland fallback.
    pub struct LinuxNativeViewHost {
        display_server: LinuxDisplayServer,
        inner: LinuxHostInner,
    }

    impl LinuxNativeViewHost {
        /// Strictly attaches to an X11 parent window; returns `Err(UnsupportedOnWayland)` on Wayland.
        pub fn from_handles(
            window_handle: RawWindowHandle,
            _display_handle: Option<RawDisplayHandle>,
            scale_factor: f32,
        ) -> Result<Self, NativeIslandError> {
            let parent_xid = extract_x11_parent_window(window_handle)?;
            let backend = RealX11Backend::connect(parent_xid)?;
            Ok(Self {
                display_server: LinuxDisplayServer::X11,
                inner: LinuxHostInner::X11(Box::new(X11HostCore::new(backend, scale_factor))),
            })
        }

        /// Attaches to X11 when available, or safely degrades to [`WaylandFallbackHost`] on Wayland.
        pub fn from_handles_or_fallback(
            window_handle: RawWindowHandle,
            display_handle: Option<RawDisplayHandle>,
            scale_factor: f32,
        ) -> Self {
            match Self::from_handles(window_handle, display_handle, scale_factor) {
                Ok(host) => host,
                Err(NativeIslandError::UnsupportedOnWayland { .. }) => Self {
                    display_server: LinuxDisplayServer::Wayland,
                    inner: LinuxHostInner::WaylandFallback(WaylandFallbackHost::new()),
                },
                Err(NativeIslandError::UnsupportedWindowHandle { .. }) => Self {
                    display_server: LinuxDisplayServer::X11,
                    inner: LinuxHostInner::Fallback(FallbackNativeViewHost::new(
                        NativeIslandUnsupportedReason::UnsupportedWindowHandle,
                    )),
                },
                Err(_) => Self {
                    display_server: LinuxDisplayServer::X11,
                    inner: LinuxHostInner::Fallback(FallbackNativeViewHost::new(
                        NativeIslandUnsupportedReason::PlatformUnavailable,
                    )),
                },
            }
        }

        pub fn display_server(&self) -> LinuxDisplayServer {
            self.display_server
        }

        pub fn field_count(&self) -> usize {
            match &self.inner {
                LinuxHostInner::X11(core) => core.field_count(),
                LinuxHostInner::WaylandFallback(_) | LinuxHostInner::Fallback(_) => 0,
            }
        }

        pub fn custom_view_count(&self) -> usize {
            match &self.inner {
                LinuxHostInner::X11(core) => core.custom_view_count(),
                LinuxHostInner::WaylandFallback(_) | LinuxHostInner::Fallback(_) => 0,
            }
        }

        pub fn control_count(&self) -> usize {
            match &self.inner {
                LinuxHostInner::X11(core) => core.control_count(),
                LinuxHostInner::WaylandFallback(_) | LinuxHostInner::Fallback(_) => 0,
            }
        }

        /// Returns the X11 child container Window XID for a live custom native view island.
        pub fn custom_view_xid(&self, id: WidgetId) -> Option<u32> {
            match &self.inner {
                LinuxHostInner::X11(core) => core.custom_view_window(id),
                LinuxHostInner::WaylandFallback(_) | LinuxHostInner::Fallback(_) => None,
            }
        }

        /// Returns the X11 child Window XID for a live unified `.native()` control.
        pub fn control_xid(&self, id: WidgetId) -> Option<u32> {
            match &self.inner {
                LinuxHostInner::X11(core) => core.control_window(id),
                LinuxHostInner::WaylandFallback(_) | LinuxHostInner::Fallback(_) => None,
            }
        }
    }

    impl NativeViewHost for LinuxNativeViewHost {
        fn create_text_input(
            &mut self,
            id: WidgetId,
            frame: Rect<f32>,
            value: &str,
            placeholder: &str,
        ) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.create_text_input(id, frame, value, placeholder),
                LinuxHostInner::WaylandFallback(fb) => {
                    fb.create_text_input(id, frame, value, placeholder);
                }
                LinuxHostInner::Fallback(fb) => fb.create_text_input(id, frame, value, placeholder),
            }
        }

        fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.update_frame(id, frame),
                LinuxHostInner::WaylandFallback(fb) => fb.update_frame(id, frame),
                LinuxHostInner::Fallback(fb) => fb.update_frame(id, frame),
            }
        }

        fn update_text(&mut self, id: WidgetId, value: &str) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.update_text(id, value),
                LinuxHostInner::WaylandFallback(fb) => fb.update_text(id, value),
                LinuxHostInner::Fallback(fb) => fb.update_text(id, value),
            }
        }

        fn blur(&mut self, id: WidgetId) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.blur(id),
                LinuxHostInner::WaylandFallback(fb) => fb.blur(id),
                LinuxHostInner::Fallback(fb) => fb.blur(id),
            }
        }

        fn set_visible(&mut self, id: WidgetId, visible: bool) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.set_visible(id, visible),
                LinuxHostInner::WaylandFallback(fb) => fb.set_visible(id, visible),
                LinuxHostInner::Fallback(fb) => fb.set_visible(id, visible),
            }
        }

        fn destroy(&mut self, id: WidgetId) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.destroy(id),
                LinuxHostInner::WaylandFallback(fb) => fb.destroy(id),
                LinuxHostInner::Fallback(fb) => fb.destroy(id),
            }
        }

        fn create_custom_view(
            &mut self,
            state: &NativeCustomViewState,
        ) -> Result<(), NativeIslandError> {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.create_custom_view(state),
                LinuxHostInner::WaylandFallback(fb) => fb.create_custom_view(state),
                LinuxHostInner::Fallback(fb) => fb.create_custom_view(state),
            }
        }

        fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.update_custom_view(id, frame, visible),
                LinuxHostInner::WaylandFallback(fb) => fb.update_custom_view(id, frame, visible),
                LinuxHostInner::Fallback(fb) => fb.update_custom_view(id, frame, visible),
            }
        }

        fn destroy_custom_view(&mut self, id: WidgetId) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.destroy_custom_view(id),
                LinuxHostInner::WaylandFallback(fb) => fb.destroy_custom_view(id),
                LinuxHostInner::Fallback(fb) => fb.destroy_custom_view(id),
            }
        }

        fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.update_viewport(logical_size, scale_factor),
                LinuxHostInner::WaylandFallback(fb) => {
                    fb.update_viewport(logical_size, scale_factor);
                }
                LinuxHostInner::Fallback(fb) => fb.update_viewport(logical_size, scale_factor),
            }
        }

        fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.drain_events(),
                LinuxHostInner::WaylandFallback(fb) => fb.drain_events(),
                LinuxHostInner::Fallback(fb) => fb.drain_events(),
            }
        }

        fn upsert_native_control(
            &mut self,
            state: &NativeControlState,
        ) -> Result<(), NativeIslandError> {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.upsert_native_control(state),
                LinuxHostInner::WaylandFallback(fb) => fb.upsert_native_control(state),
                LinuxHostInner::Fallback(fb) => fb.upsert_native_control(state),
            }
        }

        fn destroy_native_control(&mut self, id: WidgetId) {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.destroy_native_control(id),
                LinuxHostInner::WaylandFallback(fb) => fb.destroy_native_control(id),
                LinuxHostInner::Fallback(fb) => fb.destroy_native_control(id),
            }
        }

        fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
            match &mut self.inner {
                LinuxHostInner::X11(core) => core.drain_control_events(),
                LinuxHostInner::WaylandFallback(fb) => fb.drain_control_events(),
                LinuxHostInner::Fallback(fb) => fb.drain_control_events(),
            }
        }

        fn capability(&self) -> NativeIslandCapability {
            match &self.inner {
                LinuxHostInner::X11(core) => core.capability(),
                LinuxHostInner::WaylandFallback(fb) => fb.capability(),
                LinuxHostInner::Fallback(fb) => fb.capability(),
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use real_host::LinuxNativeViewHost;
