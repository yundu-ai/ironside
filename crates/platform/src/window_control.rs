//! Host extension points: raw window handles and platform window control APIs (issue 27).

use std::fmt;
use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
use winit::window::Window;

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
    fn set_taskbar_progress(&self, state: TaskbarProgressState) -> Result<(), WindowControlError>;
    fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError>;
    fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError>;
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

    fn set_taskbar_progress(&self, state: TaskbarProgressState) -> Result<(), WindowControlError> {
        let _ = state.normalized();
        #[cfg(target_arch = "wasm32")]
        {
            Err(WindowControlError::Unsupported(
                "taskbar progress is not supported on web host",
            ))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Err(WindowControlError::Unsupported(
                "taskbar progress requires a platform taskbar integration backend",
            ))
        }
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
}

/// Browser host controller returning explicit [`WindowControlError::Unsupported`] for desktop-only
/// window controls and native raw handles (ADR-0018, issue 27).
#[derive(Debug, Default, Clone, Copy)]
pub struct WebWindowController;

impl HasWindowHandle for WebWindowController {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl HasDisplayHandle for WebWindowController {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl WindowController for WebWindowController {
    fn show(&self) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window show is not supported on browser host",
        ))
    }

    fn hide(&self) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window hide is not supported on browser host",
        ))
    }

    fn focus(&self) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window focus is not supported on browser host",
        ))
    }

    fn set_title(&self, _title: &str) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "native window title control is not supported on browser host",
        ))
    }

    fn set_taskbar_progress(&self, _state: TaskbarProgressState) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "taskbar progress is not supported on browser host",
        ))
    }

    fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError> {
        Err(WindowControlError::Unsupported(
            "raw window handle is not supported on browser host",
        ))
    }

    fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError> {
        Err(WindowControlError::Unsupported(
            "raw display handle is not supported on browser host",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_progress_normalizes_and_clamps_bounds() {
        assert_eq!(
            TaskbarProgressState::Normal(1.5).normalized(),
            TaskbarProgressState::Normal(1.0)
        );
        assert_eq!(
            TaskbarProgressState::Paused(-0.4).normalized(),
            TaskbarProgressState::Paused(0.0)
        );
        assert_eq!(
            TaskbarProgressState::Error(f32::NAN).normalized(),
            TaskbarProgressState::Error(0.0)
        );
    }

    #[test]
    fn web_window_controller_explicitly_rejects_desktop_controls_and_raw_handles() {
        let web = WebWindowController;
        assert!(matches!(
            web.show(),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.hide(),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.focus(),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.set_title("x"),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.set_taskbar_progress(TaskbarProgressState::Normal(0.5)),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.raw_window_handle(),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.raw_display_handle(),
            Err(WindowControlError::Unsupported(_))
        ));
        assert!(matches!(
            web.window_handle(),
            Err(HandleError::NotSupported)
        ));
        assert!(matches!(
            web.display_handle(),
            Err(HandleError::NotSupported)
        ));
    }
}
