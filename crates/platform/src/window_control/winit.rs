//! Desktop `winit::window::Window` controller implementation.

use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use ironside_core::geometry::Size;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
#[cfg(not(target_arch = "wasm32"))]
use winit::dpi::PhysicalPosition;
use winit::window::Window;
#[cfg(not(target_arch = "wasm32"))]
use winit::window::{Fullscreen, UserAttentionType, WindowLevel};

#[cfg(not(target_arch = "wasm32"))]
use crate::native_island::{DesktopNativeViewHost, NativeIslandCapability, NativeIslandManager};

use super::{TaskbarProgressState, WindowControlError, WindowController};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn map_attention_type(critical: bool) -> UserAttentionType {
    if critical {
        UserAttentionType::Critical
    } else {
        UserAttentionType::Informational
    }
}

/// Desktop `winit::window::Window` wrapper exposing `HasWindowHandle`, `HasDisplayHandle`, and
/// [`WindowController`].
#[derive(Clone)]
pub struct WinitWindowController {
    window: Arc<Window>,
}

impl WinitWindowController {
    pub fn new(window: Arc<Window>) -> Self {
        Self { window }
    }

    pub fn window(&self) -> &Arc<Window> {
        &self.window
    }

    /// Attaches a cross-platform [`DesktopNativeViewHost`] to this window, degrading safely to
    /// `FallbackNativeViewHost` on unsupported sessions (such as Wayland).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach_native_islands(
        &self,
    ) -> (
        NativeIslandManager<DesktopNativeViewHost>,
        NativeIslandCapability,
    ) {
        let raw_scale = self.window.scale_factor() as f32;
        let scale = if raw_scale.is_finite() && raw_scale > 0.0 {
            raw_scale
        } else {
            1.0
        };
        let phys = self.window.inner_size();
        let logical = Size::new((phys.width as f32) / scale, (phys.height as f32) / scale);
        let (host, cap) = DesktopNativeViewHost::attach_or_fallback(self, self, logical, scale);
        (NativeIslandManager::new(host), cap)
    }
}

impl HasWindowHandle for WinitWindowController {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(HandleError::NotSupported)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.window_handle()
        }
    }
}

impl HasDisplayHandle for WinitWindowController {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(HandleError::NotSupported)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.display_handle()
        }
    }
}

impl WindowController for WinitWindowController {
    fn show(&self) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window show is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_visible(true);
            Ok(())
        }
    }

    fn hide(&self) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window hide is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_visible(false);
            Ok(())
        }
    }

    fn focus(&self) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window focus is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.focus_window();
            Ok(())
        }
    }

    fn set_title(&self, title: &str) -> Result<(), WindowControlError> {
        self.window.set_title(title);
        Ok(())
    }

    fn set_minimized(&self, minimized: bool) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = minimized;
            Err(WindowControlError::Unsupported(
                "window minimize is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_minimized(minimized);
            Ok(())
        }
    }

    fn set_always_on_top(&self, always_on_top: bool) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = always_on_top;
            Err(WindowControlError::Unsupported(
                "always-on-top window level is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let level = if always_on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            };
            self.window.set_window_level(level);
            Ok(())
        }
    }

    fn drag_window(&self) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window drag is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window
                .drag_window()
                .map_err(|err| WindowControlError::Platform(err.to_string()))
        }
    }

    fn set_taskbar_progress(&self, state: TaskbarProgressState) -> Result<(), WindowControlError> {
        super::taskbar::apply_taskbar_progress(&self.window, state)
    }

    fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError> {
        self.window_handle()
            .map(|h| h.as_raw())
            .map_err(|err| WindowControlError::Platform(err.to_string()))
    }

    fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError> {
        self.display_handle()
            .map(|h| h.as_raw())
            .map_err(|err| WindowControlError::Platform(err.to_string()))
    }

    fn set_maximized(&self, maximized: bool) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = maximized;
            Err(WindowControlError::Unsupported(
                "window maximize is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_maximized(maximized);
            Ok(())
        }
    }

    fn set_fullscreen(&self, fullscreen: bool) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = fullscreen;
            Err(WindowControlError::Unsupported(
                "window fullscreen is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_fullscreen(if fullscreen {
                Some(Fullscreen::Borderless(None))
            } else {
                None
            });
            Ok(())
        }
    }

    fn is_fullscreen(&self) -> Result<bool, WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window fullscreen query is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(self.window.fullscreen().is_some())
        }
    }

    fn outer_position(&self) -> Result<(i32, i32), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "window position query is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window
                .outer_position()
                .map(|p| (p.x, p.y))
                .map_err(|err| WindowControlError::Platform(err.to_string()))
        }
    }

    fn set_outer_position(&self, x: i32, y: i32) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (x, y);
            Err(WindowControlError::Unsupported(
                "window position control is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window.set_outer_position(PhysicalPosition::new(x, y));
            Ok(())
        }
    }

    fn current_monitor_size(&self) -> Result<(u32, u32, f64), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "monitor topology query is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let monitor = self
                .window
                .current_monitor()
                .ok_or_else(|| WindowControlError::Platform("no active monitor".into()))?;
            let size = monitor.size();
            Ok((size.width, size.height, monitor.scale_factor()))
        }
    }

    fn request_user_attention(&self, critical: bool) -> Result<(), WindowControlError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = critical;
            Err(WindowControlError::Unsupported(
                "user attention request is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.window
                .request_user_attention(Some(map_attention_type(critical)));
            Ok(())
        }
    }
}
