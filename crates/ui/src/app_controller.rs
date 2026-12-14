//! POC-5：面向 Android / iOS / HarmonyOS 等外部原生应用壳的统一生命周期控制器（ADR-0011）。

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_engine::runtime::{Key, Modifiers as KeyModifiers, PointerButton};
use ironside_render_gpu::{GpuRenderer, HeadlessFrame, SurfaceTarget};

use crate::desktop_host::DesktopApp;

/// `AppController` 生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLifecycleState {
    /// 尚未调用 `start` 挂载根组件。
    Uninitialized,
    /// 已挂载根组件与状态，等待宿主授予屏幕 `Surface`。
    StartedNoSurface,
    /// 已绑定 `Surface`，处于可渲染活跃态。
    Active,
    /// 应用切入后台并已释放 `Surface`，内存中的 `WidgetTree` 与 `Signal` 状态完整保留。
    Paused,
}

/// 平台无关的单指触摸阶段（映射为 POC-1 `PointerEvent`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

enum RenderBackend {
    Headless(GpuRenderer),
    LiveSurface(GpuRenderer),
}

/// 面向移动端与鸿蒙宿主暴露的 7 动作受控生命周期边界。
pub struct AppController {
    state: AppLifecycleState,
    app: Option<DesktopApp>,
    backend: Option<RenderBackend>,
    touch_active: bool,
}

impl AppController {
    /// 创建未初始化的控制器。
    pub fn new() -> Self {
        Self {
            state: AppLifecycleState::Uninitialized,
            app: None,
            backend: None,
            touch_active: false,
        }
    }

    /// 返回当前生命周期状态。
    pub fn state(&self) -> AppLifecycleState {
        self.state
    }

    /// 只读访问内部 `DesktopApp`（用于状态检查与集成测试）。
    pub fn app(&self) -> Option<&DesktopApp> {
        self.app.as_ref()
    }

    /// 动作 1：初始化并挂载根 `Component`（尚未绑定画布）。
    pub fn start<C: Component>(&mut self, root: C) {
        let mut app = DesktopApp::new(root, Size::new(360.0, 640.0), 1.0);
        app.focus_next();
        self.app = Some(app);
        self.backend = None;
        self.touch_active = false;
        self.state = AppLifecycleState::StartedNoSurface;
    }

    /// 动作 2（无头离屏画布）：绑定无头 GPU 画布并完成首帧布局。
    pub fn attach_headless_surface(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_headless_surface called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let gpu = GpuRenderer::new_headless()?;
        self.backend = Some(RenderBackend::Headless(gpu));
        self.state = AppLifecycleState::Active;
        Ok(())
    }

    /// 动作 2（原生屏幕画布）：绑定 `CAMetalLayer` / `ANativeWindow` / `OHNativeWindow` 提供的 `SurfaceTarget`。
    pub fn attach_surface(
        &mut self,
        target: impl Into<SurfaceTarget<'static>>,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        let Some(app) = self.app.as_mut() else {
            return Err(Error::PlatformError(
                "AppController::attach_surface called before start()".into(),
            ));
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        let gpu = GpuRenderer::new_with_surface(target, app.logical_size(), app.scale_factor())?;
        self.backend = Some(RenderBackend::LiveSurface(gpu));
        self.state = AppLifecycleState::Active;
        Ok(())
    }

    /// 动作 3：通知屏幕物理尺寸或高分屏倍率变化（如横竖屏旋转、折叠屏展开）。
    pub fn resize(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        app.handle_resize(physical_width, physical_height, scale_factor);
        if let Some(RenderBackend::LiveSurface(gpu)) = self.backend.as_mut() {
            gpu.resize(app.logical_size(), app.scale_factor());
        }
    }

    /// 动作 4：注入单指触摸（物理坐标自动换算逻辑坐标并经 `Hit Test` 映射为 `PointerEvent`）。
    pub fn on_touch(&mut self, phase: TouchPhase, physical_x: f32, physical_y: f32) -> bool {
        if self.state != AppLifecycleState::Active {
            return false;
        }
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        match phase {
            TouchPhase::Down => {
                self.touch_active = true;
                app.handle_physical_click(
                    f64::from(physical_x),
                    f64::from(physical_y),
                    PointerButton::Left,
                )
            }
            TouchPhase::Move => false,
            TouchPhase::Up | TouchPhase::Cancel => {
                self.touch_active = false;
                false
            }
        }
    }

    /// 动作 5：注入软键盘或外接键盘按键事件至当前聚焦 `Widget`。
    pub fn on_key(&mut self, key: Key, modifiers: KeyModifiers) -> bool {
        if !matches!(
            self.state,
            AppLifecycleState::Active | AppLifecycleState::StartedNoSurface
        ) {
            return false;
        }
        self.app
            .as_mut()
            .is_some_and(|app| app.handle_keyboard(key, modifiers))
    }

    /// 动作 6：刷新并渲染一帧；未绑定画布或后台暂停时安全返回 `Ok(None)` 不 panic。
    pub fn render_frame(&mut self) -> Result<Option<HeadlessFrame>, Error> {
        if self.state != AppLifecycleState::Active {
            return Ok(None);
        }
        let (Some(app), Some(backend)) = (self.app.as_mut(), self.backend.as_mut()) else {
            return Ok(None);
        };
        let Some(scene) = app.take_scene_if_needed() else {
            return Ok(None);
        };
        match backend {
            RenderBackend::Headless(gpu) => {
                let frame = gpu.render_to_rgba(&scene, app.logical_size(), app.scale_factor())?;
                Ok(Some(frame))
            }
            RenderBackend::LiveSurface(gpu) => {
                gpu.render_to_surface(&scene)?;
                Ok(None)
            }
        }
    }

    /// 动作 7a：应用切入后台时释放 GPU `Surface` 与渲染器，保留 `WidgetTree` 与 `Signal` 状态。
    pub fn detach_surface(&mut self) {
        if self.app.is_none() {
            return;
        }
        self.backend = None;
        self.touch_active = false;
        self.state = AppLifecycleState::Paused;
    }

    /// 动作 7b（无头恢复）：应用切回前台时重建无头画布并标记全量重绘。
    pub fn resume_headless_surface(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        self.attach_headless_surface(physical_width, physical_height, scale_factor)
    }

    /// 动作 7b（原生恢复）：应用切回前台时绑定新原生 `Surface` 并标记全量重绘。
    pub fn resume_surface(
        &mut self,
        target: impl Into<SurfaceTarget<'static>>,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<(), Error> {
        self.attach_surface(target, physical_width, physical_height, scale_factor)
    }
}

impl Default for AppController {
    fn default() -> Self {
        Self::new()
    }
}
