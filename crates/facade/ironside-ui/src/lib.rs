//! Ironside UI - 应用开发者的统一入口
//!
//! 这是 Ironside UI 框架的门面 crate，聚合了所有核心功能。

pub use ironside_types::{ComponentId, Error, IdGenerator, WidgetId};
pub use ironside_geometry::{Point, Rect, Size, Transform, Insets};
pub use ironside_reactivity::{
    signal, split_signal, with_observer, ReadSignal, Signal, Subscription, WriteSignal,
};
pub use ironside_component::{Component, NoMessage, NoProperties, VoidComponent};
pub use ironside_widget::{WidgetNode, WidgetTree};
pub use ironside_runtime::{Event, Runtime, PointerEvent, KeyboardEvent, FocusEvent, WindowEvent};
pub use ironside_layout::{FlexLayout, StackLayout, Constraints, BoxConstraints};
pub use ironside_style::{Color, FontWeight, Style, StateStyle, Border, BorderStyle, Transform as StyleTransform};
pub use ironside_scene::{RenderScene, DrawCall, ImageId, Clip, TransformOp, PathOp};
pub use ironside_render::Renderer;
pub use ironside_render_memory::MemoryRenderer;
pub use ironside_platform::{PlatformHost, Event as PlatformEvent, WindowEvent as PlatformWindowEvent, InputEvent, PointerEvent as PlatformPointerEvent, KeyboardEvent as PlatformKeyboardEvent, LifecycleEvent, Modifiers};
pub use ironside_text::{TextEditor, TextMetrics, TextStyle, TextAlign};
pub use ironside_a11y::{AccessibilityTree, AccessibleNode, Role, State};
pub use ironside_plugin_api::{PluginId, PluginVersion, PluginMetadata, ExtensionPointId};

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
        let props = C::default_properties();
        let node = component.view(&props);
        let tree = WidgetTree::new(node);
        self.runtime.set_widget_tree(tree);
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
        let app = Application::new();
        // 应用创建成功
    }
}
