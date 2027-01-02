use ironside_core::geometry::Size;

/// Surface lifecycle state machine (ADR-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceState {
    /// Ready to acquire swapchain textures and present frames.
    Ready,
    /// Reconfiguring after a size or scale-factor change.
    Resizing,
    /// Surface was lost or outdated and requires reconfiguration plus a full redraw.
    Lost,
    /// Rendering is suspended (window minimized, zero-sized, or backgrounded).
    Paused,
}

/// Tracks GPU surface state, HiDPI scale factor, and full-redraw invalidation (ADR-004).
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceLifecycle {
    state: SurfaceState,
    logical_size: Size<f32>,
    scale_factor: f32,
    needs_full_redraw: bool,
    rebuild_count: u32,
}

impl SurfaceLifecycle {
    /// Creates a lifecycle controller; starts in [`SurfaceState::Paused`] when physical dimensions degenerate to zero.
    pub fn new(logical_size: Size<f32>, scale_factor: f32) -> Self {
        let scale = sanitize_scale(scale_factor);
        let initial_state = if physical_dims(logical_size, scale).is_some() {
            SurfaceState::Ready
        } else {
            SurfaceState::Paused
        };
        Self {
            state: initial_state,
            logical_size,
            scale_factor: scale,
            needs_full_redraw: true,
            rebuild_count: 0,
        }
    }

    pub fn state(&self) -> SurfaceState {
        self.state
    }

    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Returns physical pixel dimensions, or `None` when either axis rounds to zero.
    pub fn physical_size(&self) -> Option<(u32, u32)> {
        physical_dims(self.logical_size, self.scale_factor)
    }

    pub fn needs_full_redraw(&self) -> bool {
        self.needs_full_redraw
    }

    pub fn rebuild_count(&self) -> u32 {
        self.rebuild_count
    }

    /// Transitions to [`SurfaceState::Paused`] on zero physical dimensions, or [`SurfaceState::Resizing`] otherwise.
    pub fn begin_resize(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.logical_size = logical_size;
        self.scale_factor = sanitize_scale(scale_factor);
        if self.physical_size().is_none() {
            self.state = SurfaceState::Paused;
        } else {
            self.state = SurfaceState::Resizing;
            self.needs_full_redraw = true;
        }
    }

    /// Transitions to [`SurfaceState::Lost`] and flags a full redraw after `Lost`/`Outdated` errors.
    pub fn mark_lost(&mut self) {
        self.state = SurfaceState::Lost;
        self.needs_full_redraw = true;
    }

    pub fn pause(&mut self) {
        self.state = SurfaceState::Paused;
    }

    /// Prepares reconfiguration and full redraw after returning from [`SurfaceState::Paused`].
    pub fn begin_resume(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.begin_resize(logical_size, scale_factor);
    }

    /// Transitions to [`SurfaceState::Ready`] after reconfiguration while retaining `needs_full_redraw` until [`Self::mark_rendered`].
    pub fn finish_reconfigure(&mut self) {
        if self.physical_size().is_some() {
            self.state = SurfaceState::Ready;
            self.needs_full_redraw = true;
            self.rebuild_count += 1;
        } else {
            self.state = SurfaceState::Paused;
        }
    }

    /// Clears the `needs_full_redraw` flag after a frame is presented.
    pub fn mark_rendered(&mut self) {
        self.needs_full_redraw = false;
    }
}

pub(crate) fn sanitize_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

pub(crate) fn physical_dims(logical_size: Size<f32>, scale_factor: f32) -> Option<(u32, u32)> {
    if !logical_size.width.is_finite()
        || !logical_size.height.is_finite()
        || logical_size.width <= 0.0
        || logical_size.height <= 0.0
    {
        return None;
    }
    let scale = sanitize_scale(scale_factor);
    let w = (logical_size.width * scale).round() as u32;
    let h = (logical_size.height * scale).round() as u32;
    if w == 0 || h == 0 { None } else { Some((w, h)) }
}
