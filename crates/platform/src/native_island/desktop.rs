//! Unified cross-platform [`DesktopNativeViewHost`] facade hiding OS-specific host selection.

use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

use super::{
    FallbackNativeViewHost, NativeControlState, NativeCustomViewState, NativeIslandCapability,
    NativeIslandError, NativeIslandEvent, NativeIslandUnsupportedReason, NativeViewHost,
};

/// Cross-platform desktop native view island host wrapping macOS, Windows, Linux, and fallback paths.
pub enum DesktopNativeViewHost {
    #[cfg(target_os = "macos")]
    MacOs(Box<super::macos::MacOsNativeViewHost>),
    #[cfg(target_os = "windows")]
    Win32(Box<super::windows::Win32NativeViewHost>),
    #[cfg(target_os = "linux")]
    Linux(Box<super::linux::LinuxNativeViewHost>),
    Fallback(FallbackNativeViewHost),
}

impl DesktopNativeViewHost {
    /// Strictly attaches a platform native view host to the parent window.
    ///
    /// Returns `Err(NativeIslandError::UnsupportedOnWayland)` on Linux Wayland sessions and
    /// `Err(NativeIslandError::UnsupportedWindowHandle)` when the handle does not match this OS.
    pub fn attach<W: HasWindowHandle, D: HasDisplayHandle>(
        window: &W,
        display: &D,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, NativeIslandError> {
        let window_handle =
            window
                .window_handle()
                .map_err(|err| NativeIslandError::UnsupportedWindowHandle {
                    detail: format!("failed to obtain window handle: {err}"),
                })?;
        let display_handle = display.display_handle().ok().map(|h| h.as_raw());
        Self::attach_raw(
            window_handle.as_raw(),
            display_handle,
            logical_size,
            scale_factor,
        )
    }

    /// Strictly attaches using raw handles extracted via `raw-window-handle`.
    pub fn attach_raw(
        window_handle: RawWindowHandle,
        display_handle: Option<RawDisplayHandle>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<Self, NativeIslandError> {
        let _ = (&display_handle, logical_size, scale_factor);

        #[cfg(target_os = "macos")]
        {
            match window_handle {
                RawWindowHandle::AppKit(appkit) => {
                    // SAFETY: Caller passes a live main-thread `AppKit` `NSView` window handle.
                    #[allow(unsafe_code)]
                    let host = unsafe {
                        super::macos::MacOsNativeViewHost::new(
                            appkit.ns_view.as_ptr(),
                            logical_size.height,
                        )
                    };
                    Ok(Self::MacOs(Box::new(host)))
                }
                _ => Err(NativeIslandError::UnsupportedWindowHandle {
                    detail: "expected RawWindowHandle::AppKit on macOS".into(),
                }),
            }
        }

        #[cfg(target_os = "windows")]
        {
            super::windows::Win32NativeViewHost::from_raw_handle(window_handle, scale_factor)
                .map(|host| Self::Win32(Box::new(host)))
        }

        #[cfg(target_os = "linux")]
        {
            super::linux::LinuxNativeViewHost::from_handles(
                window_handle,
                display_handle,
                scale_factor,
            )
            .map(|host| Self::Linux(Box::new(host)))
        }

        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = window_handle;
            Err(NativeIslandError::HostCreationFailed {
                detail: "native view islands are not implemented on this target OS".into(),
            })
        }
    }

    /// Attaches a native host when supported, or safely degrades to [`FallbackNativeViewHost`]
    /// while returning the runtime [`NativeIslandCapability`] report.
    pub fn attach_or_fallback<W: HasWindowHandle, D: HasDisplayHandle>(
        window: &W,
        display: &D,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> (Self, NativeIslandCapability) {
        let Ok(window_handle) = window.window_handle() else {
            let host = Self::Fallback(FallbackNativeViewHost::new(
                NativeIslandUnsupportedReason::UnsupportedWindowHandle,
            ));
            let cap = host.capability();
            return (host, cap);
        };
        let display_handle = display.display_handle().ok().map(|h| h.as_raw());
        Self::attach_raw_or_fallback(
            window_handle.as_raw(),
            display_handle,
            logical_size,
            scale_factor,
        )
    }

    /// Raw-handle companion to [`Self::attach_or_fallback`].
    pub fn attach_raw_or_fallback(
        window_handle: RawWindowHandle,
        display_handle: Option<RawDisplayHandle>,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> (Self, NativeIslandCapability) {
        match Self::attach_raw(window_handle, display_handle, logical_size, scale_factor) {
            Ok(host) => {
                let cap = host.capability();
                (host, cap)
            }
            Err(NativeIslandError::UnsupportedOnWayland { .. }) => {
                #[cfg(target_os = "linux")]
                let host = Self::Linux(Box::new(
                    super::linux::LinuxNativeViewHost::from_handles_or_fallback(
                        window_handle,
                        display_handle,
                        scale_factor,
                    ),
                ));
                #[cfg(not(target_os = "linux"))]
                let host = Self::Fallback(FallbackNativeViewHost::new(
                    NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
                ));
                let cap = host.capability();
                (host, cap)
            }
            Err(NativeIslandError::UnsupportedWindowHandle { .. }) => {
                let host = Self::Fallback(FallbackNativeViewHost::new(
                    NativeIslandUnsupportedReason::UnsupportedWindowHandle,
                ));
                let cap = host.capability();
                (host, cap)
            }
            Err(_) => {
                let host = Self::Fallback(FallbackNativeViewHost::new(
                    NativeIslandUnsupportedReason::PlatformUnavailable,
                ));
                let cap = host.capability();
                (host, cap)
            }
        }
    }

    /// Registers an optional event-loop wake callback triggered on asynchronous native edit/focus notifications.
    pub fn set_wake_callback(&mut self, callback: impl Fn() + 'static) {
        #[cfg(target_os = "macos")]
        if let Self::MacOs(host) = self {
            host.set_wake_callback(callback);
            return;
        }
        #[cfg(target_os = "windows")]
        if let Self::Win32(host) = self {
            host.set_wake_callback(callback);
            return;
        }
        let _ = callback;
    }
}

impl NativeViewHost for DesktopNativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.create_text_input(id, frame, value, placeholder),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.create_text_input(id, frame, value, placeholder),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.create_text_input(id, frame, value, placeholder),
            Self::Fallback(host) => host.create_text_input(id, frame, value, placeholder),
        }
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.update_frame(id, frame),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.update_frame(id, frame),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.update_frame(id, frame),
            Self::Fallback(host) => host.update_frame(id, frame),
        }
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.update_text(id, value),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.update_text(id, value),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.update_text(id, value),
            Self::Fallback(host) => host.update_text(id, value),
        }
    }

    fn blur(&mut self, id: WidgetId) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.blur(id),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.blur(id),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.blur(id),
            Self::Fallback(host) => host.blur(id),
        }
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.set_visible(id, visible),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.set_visible(id, visible),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.set_visible(id, visible),
            Self::Fallback(host) => host.set_visible(id, visible),
        }
    }

    fn destroy(&mut self, id: WidgetId) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.destroy(id),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.destroy(id),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.destroy(id),
            Self::Fallback(host) => host.destroy(id),
        }
    }

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.create_custom_view(state),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.create_custom_view(state),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.create_custom_view(state),
            Self::Fallback(host) => host.create_custom_view(state),
        }
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.update_custom_view(id, frame, visible),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.update_custom_view(id, frame, visible),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.update_custom_view(id, frame, visible),
            Self::Fallback(host) => host.update_custom_view(id, frame, visible),
        }
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.destroy_custom_view(id),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.destroy_custom_view(id),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.destroy_custom_view(id),
            Self::Fallback(host) => host.destroy_custom_view(id),
        }
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.update_viewport(logical_size, scale_factor),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.update_viewport(logical_size, scale_factor),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.update_viewport(logical_size, scale_factor),
            Self::Fallback(host) => host.update_viewport(logical_size, scale_factor),
        }
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.drain_events(),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.drain_events(),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.drain_events(),
            Self::Fallback(host) => host.drain_events(),
        }
    }

    fn upsert_native_control(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.upsert_native_control(state),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.upsert_native_control(state),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.upsert_native_control(state),
            Self::Fallback(host) => {
                if host.capability().unsupported_reason
                    == Some(NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed)
                {
                    return Err(NativeIslandError::UnsupportedOnWayland {
                        detail: format!(
                            "Wayland does not support foreign native child control `{}`; keep GPU fallback rendering",
                            state.descriptor.kind.discriminant_name()
                        ),
                    });
                }
                host.upsert_native_control(state)
            }
        }
    }

    fn destroy_native_control(&mut self, id: WidgetId) {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.destroy_native_control(id),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.destroy_native_control(id),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.destroy_native_control(id),
            Self::Fallback(host) => host.destroy_native_control(id),
        }
    }

    fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.drain_control_events(),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.drain_control_events(),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.drain_control_events(),
            Self::Fallback(host) => host.drain_control_events(),
        }
    }

    fn capability(&self) -> NativeIslandCapability {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacOs(host) => host.capability(),
            #[cfg(target_os = "windows")]
            Self::Win32(host) => host.capability(),
            #[cfg(target_os = "linux")]
            Self::Linux(host) => host.capability(),
            Self::Fallback(host) => host.capability(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::NonNull;

    use raw_window_handle::{RawWindowHandle, WaylandWindowHandle, WebWindowHandle};

    use super::*;

    #[test]
    fn attach_raw_rejects_mismatched_handle_and_fallback_degrades_safely() {
        let foreign = RawWindowHandle::Web(WebWindowHandle::new(1));
        let err = DesktopNativeViewHost::attach_raw(foreign, None, Size::new(640.0, 360.0), 1.0);
        assert!(matches!(
            err,
            Err(NativeIslandError::UnsupportedWindowHandle { .. })
        ));

        let (mut host, cap) = DesktopNativeViewHost::attach_raw_or_fallback(
            foreign,
            None,
            Size::new(640.0, 360.0),
            1.0,
        );
        assert!(!cap.supported);
        assert_eq!(
            cap.unsupported_reason,
            Some(NativeIslandUnsupportedReason::UnsupportedWindowHandle)
        );
        host.create_text_input(WidgetId::new(1), Rect::new(0.0, 0.0, 100.0, 32.0), "a", "");
        assert!(host.drain_events().is_empty());

        #[cfg(target_os = "linux")]
        {
            use ironside_core::native_control::{NativeControlDescriptor, NativeControlKind};
            let wl = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::dangling()));
            assert!(matches!(
                DesktopNativeViewHost::attach_raw(wl, None, Size::new(640.0, 360.0), 1.0),
                Err(NativeIslandError::UnsupportedOnWayland { .. })
            ));
            let (mut wl_host, wl_cap) = DesktopNativeViewHost::attach_raw_or_fallback(
                wl,
                None,
                Size::new(640.0, 360.0),
                1.0,
            );
            assert_eq!(
                wl_cap.unsupported_reason,
                Some(NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed)
            );
            let sw = NativeControlState::new(
                WidgetId::new(9),
                Rect::new(0.0, 0.0, 48.0, 28.0),
                NativeControlDescriptor::new(NativeControlKind::Switch {
                    checked: true,
                    label: "wl".into(),
                    disabled: false,
                }),
            );
            assert!(matches!(
                wl_host.upsert_native_control(&sw),
                Err(NativeIslandError::UnsupportedOnWayland { .. })
            ));
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = (
                NonNull::<std::ffi::c_void>::dangling(),
                WaylandWindowHandle::new,
            );
        }
    }
}
