//! Headless remote preview activation, scoped per-device theme/a11y isolation, and runtime
//! `TargetPlatform` layout context for [`AppController`] (ADR-0042 / ADR-0053).

mod runner;

#[cfg(feature = "preview-client")]
use std::sync::Arc;

#[cfg(feature = "preview-client")]
use ironside_core::scene::ImageId;
use ironside_core::scene::RenderScene;
use ironside_core::theme::SystemColorScheme;
use ironside_core::types::Error;
use ironside_core::viewport::{TargetPlatform, with_target_platform};
use ironside_widget::{ThemeMode, ThemeState, theme_signal};

use super::{AppController, AppLifecycleState, RenderBackend, SafeAreaInsets};

pub use runner::{MultiViewportPreviewRunner, RemoteSessionFrame, UploadedBitmapAsset};

/// Platform-agnostic viewport and OS preference metrics for a remote preview session.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteViewportSpec {
    pub logical_width: f32,
    pub logical_height: f32,
    pub scale_factor: f32,
    /// `[top, right, bottom, left]` in logical pixels.
    pub safe_area: [f32; 4],
    pub target_platform: TargetPlatform,
    pub dark_mode: bool,
    pub font_scale: f32,
    pub reduce_motion: bool,
}

impl Default for RemoteViewportSpec {
    fn default() -> Self {
        Self {
            logical_width: 393.0,
            logical_height: 852.0,
            scale_factor: 3.0,
            safe_area: [59.0, 0.0, 34.0, 0.0],
            target_platform: TargetPlatform::Ios,
            dark_mode: false,
            font_scale: 1.0,
            reduce_motion: false,
        }
    }
}

/// RAII guard temporarily scoping thread-local [`ThemeState`] to a single remote device session
/// and restoring the host desktop's exact [`ThemeState`] on drop so remote mobile previews never
/// clobber the local desktop window's color scheme or accessibility settings (ADR-0053).
pub(super) struct ThemeStateGuard {
    previous: ThemeState,
    changed: bool,
}

impl ThemeStateGuard {
    pub(super) fn apply(
        dark_mode: Option<bool>,
        font_scale: f32,
        reduce_motion: bool,
        force_notify: bool,
    ) -> Self {
        let sig = theme_signal();
        let previous = sig.get_untracked();
        let mut next = previous;
        if let Some(is_dark) = dark_mode {
            next.mode = ThemeMode::System;
            next.custom = None;
            next.system = if is_dark {
                SystemColorScheme::Dark
            } else {
                SystemColorScheme::Light
            };
        }
        if font_scale.is_finite() && font_scale > 0.0 {
            next.accessibility.font_scale = font_scale.clamp(0.5, 3.0);
        }
        next.accessibility.reduced_motion = reduce_motion;
        let changed = if next != previous {
            sig.set(next);
            true
        } else if force_notify {
            sig.set(next);
            false
        } else {
            false
        };
        Self { previous, changed }
    }
}

impl Drop for ThemeStateGuard {
    fn drop(&mut self) {
        if self.changed {
            let _ = theme_signal().set_if_changed(self.previous);
        }
    }
}

impl AppController {
    /// Sets the runtime [`TargetPlatform`] used while building and laying out this controller's UI.
    pub fn set_target_platform(&mut self, platform: TargetPlatform) {
        if self.target_platform != platform {
            self.target_platform = platform;
            if let Some(app) = self.app.as_mut() {
                app.request_redraw();
            }
        }
    }

    pub const fn target_platform(&self) -> TargetPlatform {
        self.target_platform
    }

    /// Runs `f` with this controller's isolated runtime `TargetPlatform` and `ThemeState`,
    /// restoring the host thread's prior `ThemeState` and `TargetPlatform` before returning.
    pub(super) fn with_remote_context<R>(
        &mut self,
        force_theme_notify: bool,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let target_platform = self.target_platform;
        let dark_mode = self.dark_mode;
        let font_scale = self.dynamic_type_scale();
        let reduce_motion = self.reduce_motion();

        with_target_platform(target_platform, || {
            let _theme =
                ThemeStateGuard::apply(dark_mode, font_scale, reduce_motion, force_theme_notify);
            if let Some(app) = self.app.as_mut() {
                let mut prefs = app.runtime().accessibility_preferences();
                prefs.font_scale = font_scale;
                prefs.reduced_motion = reduce_motion;
                app.runtime_mut().set_accessibility_preferences(prefs);
            }
            f(self)
        })
    }

    /// Activates headless remote-scene rendering without creating any local GPU or CPU surface.
    /// Fails if called before [`Self::start`] or [`Self::start_with_kernel`].
    pub fn attach_remote_preview(
        &mut self,
        logical_width: f32,
        logical_height: f32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_remote_preview called before start()".into(),
            ));
        };
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let phys_w = ((logical_width.max(1.0)) * scale).round().max(1.0) as u32;
        let phys_h = ((logical_height.max(1.0)) * scale).round().max(1.0) as u32;
        app.handle_resize(phys_w, phys_h, scale);
        self.teardown_backend();
        self.backend = Some(RenderBackend::RemoteScene);
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Applies a full set of remote device viewport metrics and accessibility/theme preferences
    /// strictly isolated to this controller without leaving thread-local theme state altered.
    pub fn apply_remote_viewport(&mut self, spec: &RemoteViewportSpec) {
        let scale = if spec.scale_factor.is_finite() && spec.scale_factor > 0.0 {
            spec.scale_factor
        } else {
            1.0
        };
        let font_scale = if spec.font_scale.is_finite() && spec.font_scale > 0.0 {
            spec.font_scale.clamp(0.5, 3.0)
        } else {
            1.0
        };
        self.dark_mode = Some(spec.dark_mode);
        self.mobile.dynamic_type_scale = font_scale;
        self.mobile.reduce_motion = spec.reduce_motion;
        self.set_target_platform(spec.target_platform);

        let phys_w = ((spec.logical_width.max(1.0)) * scale).round().max(1.0) as u32;
        let phys_h = ((spec.logical_height.max(1.0)) * scale).round().max(1.0) as u32;
        let safe = SafeAreaInsets {
            top: spec.safe_area[0],
            right: spec.safe_area[1],
            bottom: spec.safe_area[2],
            left: spec.safe_area[3],
        };

        self.with_remote_context(true, |ctrl| {
            ctrl.resize(phys_w, phys_h, scale);
            ctrl.set_safe_area_insets(safe);
            if let Some(app) = ctrl.app.as_mut() {
                let _ = app.flush_external_updates();
                app.request_redraw();
            }
        });
    }

    /// Produces the latest [`RenderScene`] for a headless remote-preview controller without
    /// presenting to a local GPU/CPU surface or clobbering the host desktop's theme state.
    pub fn render_remote_scene(&mut self, force: bool) -> Option<RenderScene> {
        if self.state != AppLifecycleState::Active {
            return None;
        }
        self.with_remote_context(force, |ctrl| {
            let _ = ctrl.sync_if_dirty();
            let app = ctrl.app.as_mut()?;
            if app.flush_external_updates() || force {
                app.request_redraw();
            }
            app.take_scene_if_needed()
        })
    }

    #[cfg(feature = "preview-client")]
    pub(crate) fn render_scene_direct(
        &mut self,
        scene: &RenderScene,
        logical_size: ironside_core::geometry::Size<f32>,
        scale_factor: f32,
    ) -> Result<Option<ironside_render_gpu::HeadlessFrame>, Error> {
        let Some(backend) = self.backend.as_mut() else {
            return Ok(None);
        };
        match backend {
            RenderBackend::Headless(gpu) => {
                let frame = gpu.render_to_rgba(scene, logical_size, scale_factor)?;
                Ok(Some(frame))
            }
            RenderBackend::ThreadedHeadless {
                host,
                next_frame_id,
            } => {
                *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                let snap = ironside_render_gpu::RenderFrameSnapshot::new(
                    Arc::new(scene.clone()),
                    logical_size,
                    scale_factor,
                    *next_frame_id,
                );
                let frame = host.render_readback_sync(snap)?;
                Ok(Some(frame))
            }
            RenderBackend::LiveSurface(gpu) => {
                gpu.render_to_surface(scene)?;
                Ok(None)
            }
            RenderBackend::ThreadedLiveSurface {
                host,
                next_frame_id,
            } => {
                *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                let snap = ironside_render_gpu::RenderFrameSnapshot::new(
                    Arc::new(scene.clone()),
                    logical_size,
                    scale_factor,
                    *next_frame_id,
                );
                let _ = host.submit_frame(snap);
                Ok(None)
            }
            #[cfg(feature = "software-renderer")]
            RenderBackend::Software(sw) => {
                let (frame, _) =
                    sw.render_to_rgba_incremental(scene, logical_size, scale_factor)?;
                Ok(Some(ironside_render_gpu::HeadlessFrame {
                    width: frame.width,
                    height: frame.height,
                    pixels: frame.pixels,
                }))
            }
            RenderBackend::RemoteScene => Ok(None),
        }
    }

    #[cfg(feature = "preview-client")]
    pub(crate) fn upload_image_direct(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Error> {
        let Some(backend) = self.backend.as_mut() else {
            return Ok(());
        };
        match backend {
            RenderBackend::Headless(gpu) | RenderBackend::LiveSurface(gpu) => {
                gpu.upload_rgba_texture(id, width, height, rgba)
            }
            #[cfg(feature = "software-renderer")]
            RenderBackend::Software(sw) => sw.upload_rgba_texture(id, width, height, rgba),
            RenderBackend::ThreadedHeadless { .. }
            | RenderBackend::ThreadedLiveSurface { .. }
            | RenderBackend::RemoteScene => Ok(()),
        }
    }
}
