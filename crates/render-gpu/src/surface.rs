use ironside_core::geometry::Size;

/// ADR-004 Surface 生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceState {
    /// 可正常获取帧并提交绘制。
    Ready,
    /// 正在因窗口缩放或倍率变化重建配置。
    Resizing,
    /// Surface 丢失或过期，需要重新配置并执行全量重绘。
    Lost,
    /// 窗口最小化或应用切后台，暂停渲染提交。
    Paused,
}

/// 管理 GPU `Surface` 状态机、高分屏倍率与全量重绘标记（对齐 ADR-004）。
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceLifecycle {
    state: SurfaceState,
    logical_size: Size<f32>,
    scale_factor: f32,
    needs_full_redraw: bool,
    rebuild_count: u32,
}

impl SurfaceLifecycle {
    /// 创建处于 `Ready` 状态的生命周期控制器。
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

    /// 当前 Surface 状态。
    pub fn state(&self) -> SurfaceState {
        self.state
    }

    /// 当前逻辑视口尺寸。
    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    /// 当前高分屏缩放倍率。
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// 计算当前物理像素尺寸；当宽高退化为 0（如最小化）时返回 `None`。
    pub fn physical_size(&self) -> Option<(u32, u32)> {
        physical_dims(self.logical_size, self.scale_factor)
    }

    /// 是否需要执行全量重绘。
    pub fn needs_full_redraw(&self) -> bool {
        self.needs_full_redraw
    }

    /// 累计配置/恢复重建次数。
    pub fn rebuild_count(&self) -> u32 {
        self.rebuild_count
    }

    /// 窗口尺寸或高分屏倍率变化：零尺寸进入 `Paused`，否则进入 `Resizing`。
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

    /// 检测到 `SurfaceError::Lost` 或 `Outdated`，转入 `Lost` 并标记全量重绘。
    pub fn mark_lost(&mut self) {
        self.state = SurfaceState::Lost;
        self.needs_full_redraw = true;
    }

    /// 窗口最小化或切入后台，暂停渲染提交。
    pub fn pause(&mut self) {
        self.state = SurfaceState::Paused;
    }

    /// 窗口恢复或切回前台，准备重建并全量重绘。
    pub fn begin_resume(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.begin_resize(logical_size, scale_factor);
    }

    /// 完成 Surface 配置/重建后转入 `Ready`，保留全量重绘标记直至下一帧提交。
    pub fn finish_reconfigure(&mut self) {
        if self.physical_size().is_some() {
            self.state = SurfaceState::Ready;
            self.needs_full_redraw = true;
            self.rebuild_count += 1;
        } else {
            self.state = SurfaceState::Paused;
        }
    }

    /// 标记一帧已完成渲染提交。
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
