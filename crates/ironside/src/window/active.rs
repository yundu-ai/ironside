//! Active native window state and per-window sync helpers (theme, IME, A11y, resize, fullscreen).

use std::sync::Arc;

use ironside_platform::WinitAccessKitAdapter;
use ironside_render_gpu::GpuRenderer;
use ironside_widget::{ThemeMode, theme_signal};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::window::{Theme, Window};

use crate::session::DesktopSession;

pub(super) struct ActiveWindow {
    pub(super) renderer: GpuRenderer,
    pub(super) window: Arc<Window>,
    pub(super) session: DesktopSession,
    pub(super) a11y: WinitAccessKitAdapter,
    pub(super) cursor_pos: (f64, f64),
    pub(super) applied_theme: Option<Option<Theme>>,
    pub(super) is_fullscreen: bool,
    pub(super) next_drop_handle: u64,
}

impl ActiveWindow {
    pub(super) fn allocate_drop_handle(&mut self) -> u64 {
        let handle = self.next_drop_handle;
        self.next_drop_handle += 1;
        handle
    }

    pub(super) fn sync_fullscreen_state(&mut self) {
        let current = self.window.fullscreen().is_some();
        if current != self.is_fullscreen {
            self.is_fullscreen = current;
            if self.session.handle_fullscreen_changed(current) {
                self.window.request_redraw();
                self.sync_a11y();
            }
        }
    }

    pub(super) fn exit_fullscreen_and_notify(&mut self) {
        self.window.set_fullscreen(None);
        if self.is_fullscreen {
            self.is_fullscreen = false;
            if self.session.handle_fullscreen_changed(false) {
                self.window.request_redraw();
                self.sync_a11y();
            }
        }
    }

    pub(super) fn sync_window_theme(&mut self) {
        let desired = match theme_signal().get_untracked().mode {
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
            ThemeMode::System => None,
        };
        if self.applied_theme != Some(desired) {
            self.applied_theme = Some(desired);
            self.window.set_theme(desired);
        }
    }

    pub(super) fn sync_ime(&self) {
        if let Some(rect) = self.session.ime_cursor_area() {
            self.window.set_ime_allowed(true);
            self.window.set_ime_cursor_area(
                LogicalPosition::new(rect.x, rect.y),
                LogicalSize::new(rect.width.max(1.0), rect.height.max(1.0)),
            );
        } else {
            self.window.set_ime_allowed(false);
        }
    }

    pub(super) fn sync_a11y(&mut self) {
        let session = &mut self.session;
        self.a11y
            .update_if_active(|| session.take_a11y_update(false));
    }

    pub(super) fn handle_resize(&mut self, phys_w: u32, phys_h: u32, scale: f32) {
        self.session.resize(phys_w, phys_h, scale);
        self.renderer
            .resize(self.session.logical_size(), self.session.scale_factor());
        self.window.request_redraw();
        self.sync_a11y();
    }
}
