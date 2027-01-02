//! Windowed surface lifecycle transitions and frame presentation (with intermediate target
//! fallback when the swapchain lacks `COPY_SRC` and the scene uses `backdrop_blur`).

use ironside_core::geometry::Size;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::types::Error;

use crate::surface::SurfaceState;

use super::GpuRenderer;

impl GpuRenderer {
    /// Reconfigures the surface for a new logical size or scale factor and marks a full redraw.
    pub fn resize(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resize(logical_size, scale_factor);
        self.layer_state.reset_transient_targets();
        self.reconfigure_surface_if_active();
    }

    /// Suspends surface submission while minimized or backgrounded.
    pub fn pause(&mut self) {
        self.lifecycle.pause();
    }

    /// Resumes rendering after minimization or backgrounding, reconfiguring the surface for a full redraw.
    pub fn resume(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.lifecycle.begin_resume(logical_size, scale_factor);
        self.layer_state.reset_transient_targets();
        self.reconfigure_surface_if_active();
    }

    /// Recovers from a lost or outdated surface by reconfiguring it and marking a full redraw.
    pub fn handle_surface_lost(&mut self) {
        self.lifecycle.mark_lost();
        self.layer_state.reset_transient_targets();
        self.reconfigure_surface_if_active();
    }

    /// Presents `scene` to the active surface; returns `Ok(false)` without error when paused or timed out.
    pub fn render_to_surface(&mut self, scene: &RenderScene) -> Result<bool, Error> {
        if self.lifecycle.state() == SurfaceState::Paused {
            return Ok(false);
        }
        if self.lifecycle.state() != SurfaceState::Ready {
            self.reconfigure_surface_if_active();
        }
        if self.lifecycle.state() != SurfaceState::Ready {
            return Ok(false);
        }

        let (output, supports_copy_src) = {
            let Some(active) = self.surface.as_ref() else {
                return Err(Error::RenderError(
                    "render_to_surface called on headless GpuRenderer".into(),
                ));
            };
            let copy_src = active.supports_copy_src;
            let frame = match active.surface.get_current_texture() {
                Ok(frame) => frame,
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    self.handle_surface_lost();
                    let active = self.surface.as_ref().expect("surface exists");
                    active.surface.get_current_texture().map_err(|err| {
                        Error::RenderError(format!("surface recovery failed: {err}"))
                    })?
                }
                Err(wgpu::SurfaceError::Timeout) => return Ok(false),
                Err(err) => {
                    return Err(Error::RenderError(format!("surface acquire failed: {err}")));
                }
            };
            (frame, copy_src)
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (width, height) = self.lifecycle.physical_size().unwrap_or((1, 1));
        let scale = self.lifecycle.scale_factor();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ironside-surface-encoder"),
            });
        let needs_blur_fallback = !supports_copy_src
            && scene.draw_calls.iter().any(|c| {
                matches!(
                    c,
                    DrawCall::PushLayer { backdrop_blur, .. }
                        if backdrop_blur.is_finite() && *backdrop_blur > 0.0
                )
            });
        if needs_blur_fallback {
            let fallback = self
                .layer_state
                .ensure_fallback_main(&self.device, width, height);
            let fallback_tex = fallback.texture.clone();
            let fallback_view = fallback.view.clone();
            self.encode_scene(
                &mut encoder,
                &fallback_view,
                Some(&fallback_tex),
                scene,
                width,
                height,
                scale,
            );
            self.clip_pool.upload(&self.device, &self.queue);
            self.layer_state.blit_fallback_main_to_surface(
                &self.device,
                &self.queue,
                &mut encoder,
                &mut self.buffer_pool.layers,
                &view,
                width,
                height,
                self.clip_pool.bind_group(),
            );
        } else {
            let main_tex = supports_copy_src.then_some(&output.texture);
            self.encode_scene(&mut encoder, &view, main_tex, scene, width, height, scale);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        self.arm_external_release_callbacks();
        output.present();
        self.lifecycle.mark_rendered();
        Ok(true)
    }

    /// Returns `true` when this renderer owns an active presentation surface.
    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    /// Blocks until all previously submitted GPU work and `on_submitted_work_done` callbacks complete.
    pub fn poll_gpu_callbacks(&self) -> Result<(), Error> {
        self.device
            .poll(wgpu::PollType::Wait)
            .map_err(|err| Error::RenderError(format!("device poll failed: {err}")))?;
        Ok(())
    }

    /// Pauses presentation, drains in-flight GPU work, resets transient targets, and releases
    /// any active GPU surface so mobile/desktop hosts can safely enter background state.
    pub fn suspend_and_release_surface(&mut self) -> Result<(), Error> {
        self.lifecycle.pause();
        let poll_res = self.poll_gpu_callbacks();
        self.layer_state.reset_transient_targets();
        self.surface = None;
        poll_res
    }

    /// Registers a platform-neutral device-lost callback invoked only on unexpected GPU resets
    /// (clean renderer shutdown / destruction does not trigger this callback).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_device_lost_callback(&self, on_lost: impl Fn(String) + Send + 'static) {
        self.device
            .set_device_lost_callback(move |reason, message| {
                if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                    on_lost(message);
                }
            });
    }

    pub(super) fn reconfigure_surface_if_active(&mut self) {
        let Some((w, h)) = self.lifecycle.physical_size() else {
            self.lifecycle.pause();
            return;
        };
        if let Some(active) = self.surface.as_mut() {
            active.config.width = w;
            active.config.height = h;
            active.surface.configure(&self.device, &active.config);
        }
        self.lifecycle.finish_reconfigure();
    }
}
