//! POC-4：统一 Native View Island 协议、双向防回环同步与焦点独占边界（ADR-0011）。

use std::collections::{HashMap, HashSet};

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

/// 桌面原生控件岛宿主契约（Z-order 固定位于 GPU 自绘层之上）。
pub trait NativeViewHost {
    /// 创建原生单行文本输入框子视图。
    fn create_text_input(&mut self, id: WidgetId, frame: Rect<f32>, value: &str, placeholder: &str);

    /// 按最新 `ComputedGeometry` 同步原生子视图逻辑坐标与尺寸。
    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>);

    /// 将 Rust 侧状态回写到原生输入框（调用方已保证去重防回环）。
    fn update_text(&mut self, id: WidgetId, value: &str);

    /// 主动令指定原生视图失焦，将键盘焦点归还 Rust `Runtime`。
    fn blur(&mut self, id: WidgetId);

    /// 销毁原生子视图并释放平台资源。
    fn destroy(&mut self, id: WidgetId);
}

/// 单个待同步的原生单行文本输入框期望状态（由 `WidgetTree` + `LayoutTree` 推导）。
#[derive(Debug, Clone, PartialEq)]
pub struct NativeTextInputState {
    pub id: WidgetId,
    pub frame: Rect<f32>,
    pub value: String,
    pub placeholder: String,
}

#[derive(Debug, Clone, PartialEq)]
struct LiveIsland {
    frame: Rect<f32>,
    value: String,
}

/// 管理原生控件岛生命周期、防回环双向文本同步与焦点独占的平台无关协调器。
pub struct NativeIslandManager<H: NativeViewHost> {
    host: H,
    live: HashMap<WidgetId, LiveIsland>,
    native_focused: Option<WidgetId>,
}

impl<H: NativeViewHost> NativeIslandManager<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            live: HashMap::new(),
            native_focused: None,
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    /// 返回当前持有原生系统焦点的控件岛 `WidgetId`（若有）。
    pub fn native_focused(&self) -> Option<WidgetId> {
        self.native_focused
    }

    /// 键盘输入是否应路由给 Rust `Runtime`；原生控件岛聚焦时返回 `false`（由原生独占键盘与 IME）。
    pub fn should_route_keyboard_to_runtime(&self) -> bool {
        self.native_focused.is_none()
    }

    /// 按当前布局与状态快照同步原生子视图的创建、几何更新、防回环文本回写与卸载销毁。
    pub fn sync(&mut self, desired: &[NativeTextInputState]) {
        let desired_ids: HashSet<WidgetId> = desired.iter().map(|s| s.id).collect();

        let removed: Vec<WidgetId> = self
            .live
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        for id in removed {
            self.live.remove(&id);
            if self.native_focused == Some(id) {
                self.native_focused = None;
            }
            self.host.destroy(id);
        }

        for spec in desired {
            match self.live.get_mut(&spec.id) {
                None => {
                    self.host.create_text_input(
                        spec.id,
                        spec.frame,
                        &spec.value,
                        &spec.placeholder,
                    );
                    self.live.insert(
                        spec.id,
                        LiveIsland {
                            frame: spec.frame,
                            value: spec.value.clone(),
                        },
                    );
                }
                Some(entry) => {
                    if entry.frame != spec.frame {
                        entry.frame = spec.frame;
                        self.host.update_frame(spec.id, spec.frame);
                    }
                    if entry.value != spec.value {
                        entry.value = spec.value.clone();
                        self.host.update_text(spec.id, &spec.value);
                    }
                }
            }
        }
    }

    /// 原生控件岛报告自身获焦（忽略已卸载的过期 ID）。
    pub fn on_native_focus(&mut self, id: WidgetId) {
        if self.live.contains_key(&id) {
            self.native_focused = Some(id);
        }
    }

    /// 原生控件岛报告自身失焦。
    pub fn on_native_blur(&mut self, id: WidgetId) {
        if self.native_focused == Some(id) {
            self.native_focused = None;
        }
    }

    /// 原生输入框报告用户输入新文本；若该控件仍存活且文本变化，更新内部镜像并返回新文本（阻断下次 `sync` 回环）。
    pub fn on_native_text_changed(&mut self, id: WidgetId, new_text: String) -> Option<String> {
        let entry = self.live.get_mut(&id)?;
        if entry.value == new_text {
            return None;
        }
        entry.value = new_text.clone();
        Some(new_text)
    }

    /// 用户点击了 GPU 自绘区域：若点击目标非当前聚焦的原生控件岛，则主动令原生视图失焦并将焦点归还 `Runtime`。
    pub fn on_gpu_pointer_down(&mut self, hit_widget: Option<WidgetId>) {
        if let Some(focused_id) = self.native_focused {
            if hit_widget != Some(focused_id) {
                self.native_focused = None;
                self.host.blur(focused_id);
            }
        }
    }

    /// 当前存活的原生控件岛数量。
    pub fn live_count(&self) -> usize {
        self.live.len()
    }
}

/// 记录给自动化契约测试使用的单次 `NativeViewHost` 调用。
#[derive(Debug, Clone, PartialEq)]
pub enum NativeHostCall {
    Create {
        id: WidgetId,
        frame: Rect<f32>,
        value: String,
        placeholder: String,
    },
    UpdateFrame {
        id: WidgetId,
        frame: Rect<f32>,
    },
    UpdateText {
        id: WidgetId,
        value: String,
    },
    Blur {
        id: WidgetId,
    },
    Destroy {
        id: WidgetId,
    },
}

/// 零窗口依赖的内存 Mock 原生视图宿主，用于 CI 与本地自动化契约回归测试。
#[derive(Debug, Default)]
pub struct MockNativeViewHost {
    calls: Vec<NativeHostCall>,
}

impl MockNativeViewHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn calls(&self) -> &[NativeHostCall] {
        &self.calls
    }

    pub fn clear_calls(&mut self) {
        self.calls.clear();
    }
}

impl NativeViewHost for MockNativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        self.calls.push(NativeHostCall::Create {
            id,
            frame,
            value: value.to_string(),
            placeholder: placeholder.to_string(),
        });
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        self.calls.push(NativeHostCall::UpdateFrame { id, frame });
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        self.calls.push(NativeHostCall::UpdateText {
            id,
            value: value.to_string(),
        });
    }

    fn blur(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::Blur { id });
    }

    fn destroy(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::Destroy { id });
    }
}
