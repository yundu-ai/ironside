#[cfg(feature = "wasm-debug-host")]
use raw_window_handle::{HandleError, HasDisplayHandle, HasWindowHandle};
#[cfg(all(not(feature = "wasm-debug-host"), not(feature = "winit-host")))]
use raw_window_handle::{HandleError, HasDisplayHandle, HasWindowHandle};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

#[cfg(feature = "wasm-debug-host")]
use super::WebWindowController;
#[cfg(not(feature = "winit-host"))]
use super::WinitWindowController;
#[cfg(all(feature = "winit-host", not(target_arch = "wasm32")))]
use super::map_attention_type;
use super::{
    TBPF_FLAG_ERROR, TBPF_FLAG_INDETERMINATE, TBPF_FLAG_NOPROGRESS, TBPF_FLAG_NORMAL,
    TBPF_FLAG_PAUSED, TaskbarProgressState, WINDOWS_PROGRESS_TOTAL, WindowControlError,
    WindowController, format_dock_badge_label, map_windows_progress,
};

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
fn taskbar_progress_formats_macos_dock_badges_and_windows_itaskbarlist3_flags() {
    assert_eq!(format_dock_badge_label(TaskbarProgressState::None), None);
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Indeterminate),
        Some("…".to_string())
    );
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Normal(0.42)),
        Some("42%".to_string())
    );
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Paused(1.4)),
        Some("100%".to_string())
    );
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Error(0.3)),
        Some("!".to_string())
    );

    assert_eq!(
        map_windows_progress(TaskbarProgressState::None),
        (TBPF_FLAG_NOPROGRESS, None)
    );
    assert_eq!(
        map_windows_progress(TaskbarProgressState::Indeterminate),
        (TBPF_FLAG_INDETERMINATE, None)
    );
    assert_eq!(
        map_windows_progress(TaskbarProgressState::Normal(0.42)),
        (TBPF_FLAG_NORMAL, Some(4_200))
    );
    assert_eq!(
        map_windows_progress(TaskbarProgressState::Paused(0.75)),
        (TBPF_FLAG_PAUSED, Some(7_500))
    );
    assert_eq!(
        map_windows_progress(TaskbarProgressState::Error(1.5)),
        (TBPF_FLAG_ERROR, Some(WINDOWS_PROGRESS_TOTAL))
    );
}

#[cfg(feature = "wasm-debug-host")]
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
        web.set_minimized(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.set_always_on_top(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.drag_window(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.set_taskbar_progress(TaskbarProgressState::Normal(0.5)),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.set_maximized(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.set_fullscreen(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.is_fullscreen(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.outer_position(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.set_outer_position(0, 0),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.current_monitor_size(),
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
        web.request_user_attention(false),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        web.request_user_attention(true),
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

struct MinimalController;

impl WindowController for MinimalController {
    fn show(&self) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn hide(&self) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn focus(&self) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn set_title(&self, _title: &str) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn set_minimized(&self, _minimized: bool) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn set_always_on_top(&self, _always_on_top: bool) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn drag_window(&self) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn set_taskbar_progress(&self, _state: TaskbarProgressState) -> Result<(), WindowControlError> {
        Ok(())
    }
    fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError> {
        Err(WindowControlError::Unsupported("stub"))
    }
    fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError> {
        Err(WindowControlError::Unsupported("stub"))
    }
}

#[test]
fn window_controller_default_request_user_attention_is_unsupported_and_maps_attention_levels() {
    let stub = MinimalController;
    assert!(matches!(
        stub.request_user_attention(false),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.request_user_attention(true),
        Err(WindowControlError::Unsupported(_))
    ));

    #[cfg(all(feature = "winit-host", not(target_arch = "wasm32")))]
    {
        assert_eq!(
            map_attention_type(true),
            winit::window::UserAttentionType::Critical
        );
        assert_eq!(
            map_attention_type(false),
            winit::window::UserAttentionType::Informational
        );
    }
}

#[test]
fn window_controller_default_is_fullscreen_is_unsupported_and_can_be_overridden() {
    let stub = MinimalController;
    assert!(matches!(
        stub.is_fullscreen(),
        Err(WindowControlError::Unsupported(_))
    ));

    struct FullscreenController(bool);
    impl WindowController for FullscreenController {
        fn show(&self) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn hide(&self) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn focus(&self) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn set_title(&self, _title: &str) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn set_minimized(&self, _minimized: bool) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn set_always_on_top(&self, _always_on_top: bool) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn drag_window(&self) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn set_taskbar_progress(
            &self,
            _state: TaskbarProgressState,
        ) -> Result<(), WindowControlError> {
            Ok(())
        }
        fn raw_window_handle(&self) -> Result<RawWindowHandle, WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn raw_display_handle(&self) -> Result<RawDisplayHandle, WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn is_fullscreen(&self) -> Result<bool, WindowControlError> {
            Ok(self.0)
        }
    }

    assert_eq!(FullscreenController(false).is_fullscreen(), Ok(false));
    assert_eq!(FullscreenController(true).is_fullscreen(), Ok(true));
}

#[cfg(not(feature = "winit-host"))]
#[test]
fn winit_window_controller_stub_rejects_controls_when_winit_host_disabled() {
    let stub = WinitWindowController::disabled_stub();
    assert!(matches!(
        stub.is_fullscreen(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.show(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.hide(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.focus(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.set_title("x"),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.set_minimized(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.set_always_on_top(true),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.drag_window(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.set_taskbar_progress(TaskbarProgressState::Normal(0.5)),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.raw_window_handle(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.raw_display_handle(),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.window_handle(),
        Err(HandleError::NotSupported)
    ));
    assert!(matches!(
        stub.display_handle(),
        Err(HandleError::NotSupported)
    ));
}
