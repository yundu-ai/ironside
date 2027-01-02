//! Host extension points: raw window handles and platform window control APIs (issue 27).

mod taskbar;
#[cfg(test)]
mod tests;
#[cfg(feature = "wasm-debug-host")]
mod web;
#[cfg(feature = "winit-host")]
mod winit;

use std::fmt;

use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

#[cfg(feature = "winit-host")]
pub use taskbar::apply_taskbar_progress;
pub use taskbar::{
    TBPF_FLAG_ERROR, TBPF_FLAG_INDETERMINATE, TBPF_FLAG_NOPROGRESS, TBPF_FLAG_NORMAL,
    TBPF_FLAG_PAUSED, WINDOWS_PROGRESS_TOTAL, format_dock_badge_label, map_windows_progress,
};
#[cfg(feature = "wasm-debug-host")]
pub use web::WebWindowController;
#[cfg(feature = "winit-host")]
pub use winit::WinitWindowController;
#[cfg(all(feature = "winit-host", test, not(target_arch = "wasm32")))]
pub(crate) use winit::map_attention_type;
#[cfg(not(feature = "winit-host"))]
pub use winit_stub::WinitWindowController;

/// Cross-platform taskbar / dock progress bar state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TaskbarProgressState {
    None,
    Indeterminate,
    Normal(f32),
    Paused(f32),
    Error(f32),
}

impl TaskbarProgressState {
    /// Clamps determinate progress fractions into `[0.0, 1.0]`.
    pub fn normalized(self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Indeterminate => Self::Indeterminate,
            Self::Normal(v) => Self::Normal(clamp_unit(v)),
            Self::Paused(v) => Self::Paused(clamp_unit(v)),
            Self::Error(v) => Self::Error(clamp_unit(v)),
        }
    }
}

fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Explicit outcome error for window control and raw handle requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowControlError {
    Unsupported(&'static str),
    Platform(String),
}

impl fmt::Display for WindowControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(reason) => write!(f, "window control unsupported: {reason}"),
            Self::Platform(msg) => write!(f, "window control platform error: {msg}"),
        }
    }
}

impl std::error::Error for WindowControlError {}

/// Platform-agnostic window control interface exposed to host extensions.
pub trait WindowController {
    fn show(&self) -> Result<(), WindowControlError>;
    fn hide(&self) -> Result<(), WindowControlError>;
    fn focus(&self) -> Result<(), WindowControlError>;
    fn set_title(&self, title: &str) -> Result<(), WindowControlError>;
    fn set_minimized(&self, minimized: bool) -> Result<(), WindowControlError>;
    fn set_always_on_top(&self, always_on_top: bool) -> Result<(), WindowControlError>;
    fn drag_window(&self) -> Result<(), WindowControlError>;
    fn set_taskbar_progress(&self, state: TaskbarProgressState) -> Result<(), WindowControlError>;
    fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError>;
    fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError>;

    fn set_maximized(&self, _maximized: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window maximize is not supported by this controller",
        ))
    }

    fn set_fullscreen(&self, _fullscreen: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window fullscreen is not supported by this controller",
        ))
    }

    fn is_fullscreen(&self) -> Result<bool, WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window fullscreen query is not supported by this controller",
        ))
    }

    fn outer_position(&self) -> Result<(i32, i32), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window position query is not supported by this controller",
        ))
    }

    fn set_outer_position(&self, _x: i32, _y: i32) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window position control is not supported by this controller",
        ))
    }

    /// Returns `(physical_width, physical_height, scale_factor)` of the active display monitor.
    fn current_monitor_size(&self) -> Result<(u32, u32, f64), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "monitor topology query is not supported by this controller",
        ))
    }

    /// Requests user attention via the OS dock/taskbar (critical bounces/flashes persistently).
    fn request_user_attention(&self, _critical: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "user attention request is not supported by this controller",
        ))
    }
}

#[cfg(not(feature = "winit-host"))]
mod winit_stub {
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
        RawWindowHandle, WindowHandle,
    };

    use super::{TaskbarProgressState, WindowControlError, WindowController};

    /// Stub desktop window controller exported when `winit-host` is disabled so downstream
    /// re-exports remain source-compatible without depending on `winit`.
    #[derive(Debug, Clone)]
    pub struct WinitWindowController {
        _private: (),
    }

    #[cfg(test)]
    impl WinitWindowController {
        pub(crate) const fn disabled_stub() -> Self {
            Self { _private: () }
        }
    }

    impl HasWindowHandle for WinitWindowController {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::NotSupported)
        }
    }

    impl HasDisplayHandle for WinitWindowController {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Err(HandleError::NotSupported)
        }
    }

    impl WindowController for WinitWindowController {
        fn show(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn hide(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn focus(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn set_title(&self, _title: &str) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn set_minimized(&self, _minimized: bool) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn set_always_on_top(&self, _always_on_top: bool) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn drag_window(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn set_taskbar_progress(
            &self,
            _state: TaskbarProgressState,
        ) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }

        fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError> {
            Err(WindowControlError::Unsupported(
                "winit-host feature is disabled",
            ))
        }
    }
}
