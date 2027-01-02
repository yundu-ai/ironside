//! Browser window controller returning explicit unsupported errors for desktop-only controls.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};

use super::{TaskbarProgressState, WindowControlError, WindowController};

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

    fn set_minimized(&self, _minimized: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window minimize is not supported on browser host",
        ))
    }

    fn set_always_on_top(&self, _always_on_top: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "always-on-top window level is not supported on browser host",
        ))
    }

    fn drag_window(&self) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "window drag is not supported on browser host",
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

    fn request_user_attention(&self, _critical: bool) -> Result<(), WindowControlError> {
        Err(WindowControlError::Unsupported(
            "user attention request is not supported on browser host",
        ))
    }
}
