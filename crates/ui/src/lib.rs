//! Ironside UI - 应用开发者的统一入口
//!
//! 这是 Ironside UI 框架的门面 crate，聚合了所有核心功能。

pub mod app_controller;
pub mod desktop_host;
pub mod mobile_bridge;
pub mod todo_app;

pub use app_controller::{AppController, AppLifecycleState, TouchPhase};
pub use desktop_host::{DesktopApp, DesktopWakeEvent, WinitHost};
pub use ironside_engine::semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, SemanticViewContext,
    ViewOverrideRegistry,
};
pub use ironside_render_gpu::{
    CosmicTextMeasurer, GpuRenderer, HeadlessFrame, SurfaceLifecycle, SurfaceState,
};

pub use ironside_core::a11y::{AccessibilityTree, AccessibleNode, Role, State};
pub use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionOutcome, ActionRequest, ActionRisk, Actor, ActorKind,
    Revision, TraceContext,
};
pub use ironside_core::component::{BuildContext, Component, VoidComponent, WidgetNode};
pub use ironside_core::geometry::{Insets, Point, Rect, Size, Transform};
pub use ironside_core::render::Renderer;
pub use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, TransformOp};
pub use ironside_core::semantic::{
    ActionBinding, NodeId, SemanticKey, SemanticKeyError, SemanticNode, SemanticNodeDraft,
    SemanticRole, SemanticState, SemanticTree, SemanticTreeBuilder, SemanticTreeError,
};
pub use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Overflow, StackAlign, StackLayout, StateStyle, Style,
};
pub use ironside_core::text::{TextAlign, TextEditor, TextMetrics, TextStyle};
pub use ironside_core::types::{ComponentId, Error, IdGenerator, WidgetId};
pub use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
pub use ironside_engine::layout::{
    ComputedGeometry, Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder, TextMeasurer,
};
pub use ironside_engine::memory_renderer::MemoryRenderer;
pub use ironside_engine::runtime::{
    ChangeSubscription, Event, EventPropagation, FocusEvent, Key, KeyboardEvent,
    Modifiers as KeyModifiers, PointerButton, PointerEvent, Runtime, WidgetChanges, WindowEvent,
};
pub use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata};
pub use ironside_platform::{
    Event as PlatformEvent, InputEvent, KeyboardEvent as PlatformKeyboardEvent, LifecycleEvent,
    MockNativeViewHost, Modifiers, NativeHostCall, NativeIslandManager, NativeTextInputState,
    NativeViewHost, PlatformHost, PointerEvent as PlatformPointerEvent, WindowConfig,
    WindowEvent as PlatformWindowEvent,
};
pub use ironside_plugins::api::{ExtensionPointId, PluginId, PluginMetadata, PluginVersion};
pub use ironside_protocol as protocol;
pub use ironside_reactivity::{
    ReadSignal, Signal, Subscription, WriteSignal, signal, split_signal, with_observer,
};
pub use ironside_render_terminal::{
    Cell, CellBuffer, CellRect, TerminalApp, TerminalColorMode, TerminalHost, TerminalInput,
    TerminalRenderer, TerminalTextMeasurer, map_crossterm_event,
};

/// 应用结构
pub struct Application {
    runtime: Runtime,
}

impl Application {
    /// 创建新的应用
    pub fn new() -> Self {
        Self {
            runtime: Runtime::new(),
        }
    }

    /// 设置组件
    pub fn with_component<C: Component>(mut self, component: C) -> Self {
        self.runtime.mount(component);
        self
    }

    /// 运行应用
    pub fn run<H: PlatformHost>(self, host: &mut H) -> Result<(), Error> {
        host.show_window()?;
        host.run_event_loop(|_event| {
            // TODO: 处理事件
            true
        })
    }
}

impl Default for Application {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_application_creation() {
        let _app = Application::new();
    }
}
