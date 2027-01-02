//! Decoupled [`RenderThreadHost`] attachment, mailbox submission, barriers, and shutdown for
//! [`AppController`] (ADR-0029).

use std::sync::Arc;

use ironside_core::types::Error;
use ironside_render_gpu::{
    GpuRenderer, RenderFrameSnapshot, RenderThreadHost, RenderThreadStats, SurfaceTarget,
};

use super::super::{AppController, AppLifecycleState};
use super::RenderBackend;

impl AppController {
    /// Attaches a decoupled headless [`RenderThreadHost`] owning a dedicated GPU thread behind a
    /// 1-slot conflating mailbox (ADR-0029).
    pub fn attach_headless_threaded(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_headless_threaded called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let logical = app.logical_size();
        let scale = app.scale_factor();
        let gpu = GpuRenderer::new_headless()?;
        let host = RenderThreadHost::spawn(gpu)?;
        host.resize_barrier(logical, scale)?;
        self.teardown_backend();
        self.backend = Some(RenderBackend::ThreadedHeadless {
            host,
            next_frame_id: 0,
        });
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Attaches a native surface backed by a dedicated [`RenderThreadHost`] submission thread.
    pub fn attach_surface_threaded(
        &mut self,
        target: impl Into<SurfaceTarget<'static>>,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_surface_threaded called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let gpu = GpuRenderer::new_with_surface(target, app.logical_size(), app.scale_factor())?;
        let host = RenderThreadHost::spawn(gpu)?;
        self.teardown_backend();
        self.backend = Some(RenderBackend::ThreadedLiveSurface {
            host,
            next_frame_id: 0,
        });
        self.sync_physics_viewport();
        self.activate_and_sync();
        Ok(())
    }

    /// Upgrades an attached direct GPU backend (`HeadlessGpu` or `LiveSurfaceGpu`) onto a
    /// decoupled [`RenderThreadHost`]. No-op if already threaded.
    pub fn enable_render_thread(&mut self) -> Result<(), Error> {
        let current = self.backend.take();
        match current {
            Some(RenderBackend::Headless(gpu)) => {
                let host = RenderThreadHost::spawn(gpu)?;
                if let Some(app) = self.app.as_ref() {
                    host.resize_barrier(app.logical_size(), app.scale_factor())?;
                }
                self.backend = Some(RenderBackend::ThreadedHeadless {
                    host,
                    next_frame_id: 0,
                });
                Ok(())
            }
            Some(RenderBackend::LiveSurface(gpu)) => {
                let host = RenderThreadHost::spawn(gpu)?;
                self.backend = Some(RenderBackend::ThreadedLiveSurface {
                    host,
                    next_frame_id: 0,
                });
                Ok(())
            }
            Some(already @ RenderBackend::ThreadedHeadless { .. })
            | Some(already @ RenderBackend::ThreadedLiveSurface { .. }) => {
                self.backend = Some(already);
                Ok(())
            }
            other => {
                self.backend = other;
                Err(Error::PlatformError(
                    "AppController::enable_render_thread requires an attached GPU backend".into(),
                ))
            }
        }
    }

    /// Non-blockingly submits the current dirty `RenderScene` into the decoupled
    /// [`RenderThreadHost`] 1-slot conflating mailbox. Returns `Ok(true)` if submitted.
    pub fn submit_frame_threaded(&mut self) -> Result<bool, Error> {
        if self.state != AppLifecycleState::Active {
            return Ok(false);
        }
        let _ = self.sync_if_dirty();
        let (Some(app), Some(backend)) = (self.app.as_mut(), self.backend.as_mut()) else {
            return Ok(false);
        };
        if app.flush_external_updates() {
            app.request_redraw();
        }
        let Some(scene) = app.take_scene_if_needed() else {
            return Ok(false);
        };
        match backend {
            RenderBackend::ThreadedHeadless {
                host,
                next_frame_id,
            }
            | RenderBackend::ThreadedLiveSurface {
                host,
                next_frame_id,
            } => {
                *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                let snap = RenderFrameSnapshot::new(
                    Arc::new(scene),
                    app.logical_size(),
                    app.scale_factor(),
                    *next_frame_id,
                );
                Ok(host.submit_frame(snap))
            }
            _ => Err(Error::PlatformError(
                "AppController::submit_frame_threaded requires a threaded GPU backend".into(),
            )),
        }
    }

    /// Waits for all queued frames on the decoupled [`RenderThreadHost`] to finish rendering.
    pub fn flush_render_thread(&self) -> Result<Option<RenderThreadStats>, Error> {
        match self.backend.as_ref() {
            Some(
                RenderBackend::ThreadedHeadless { host, .. }
                | RenderBackend::ThreadedLiveSurface { host, .. },
            ) => host.flush_barrier().map(Some),
            _ => Ok(None),
        }
    }

    /// Returns cumulative frame counters and lifecycle status when running on [`RenderThreadHost`].
    pub fn render_thread_stats(&self) -> Option<RenderThreadStats> {
        match self.backend.as_ref() {
            Some(
                RenderBackend::ThreadedHeadless { host, .. }
                | RenderBackend::ThreadedLiveSurface { host, .. },
            ) => Some(host.stats()),
            _ => None,
        }
    }

    /// Synchronously drains and shuts down the decoupled [`RenderThreadHost`], returning its final
    /// statistics if a threaded backend was active.
    pub fn shutdown_render_thread(&mut self) -> Option<RenderThreadStats> {
        match self.backend.take() {
            Some(
                RenderBackend::ThreadedHeadless { host, .. }
                | RenderBackend::ThreadedLiveSurface { host, .. },
            ) => Some(host.shutdown_barrier()),
            other => {
                self.backend = other;
                None
            }
        }
    }
}
