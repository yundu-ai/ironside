//! Ironside 组件定义
//!
//! 组件是 UI 的基本构建块，负责描述 UI 语义、属性、状态订阅和子组件组合。

use ironside_types::ComponentId;
use ironside_widget::WidgetNode;

/// 组件 trait
///
/// 所有 Ironside 组件必须实现此 trait。
pub trait Component: 'static + Send + Sync {
    /// 组件的属性类型
    type Properties;

    /// 组件的消息类型（用于事件处理）
    type Message;

    /// 创建组件的默认属性
    fn default_properties() -> Self::Properties;

    /// 获取组件的视图（Widget Tree）
    fn view(&self, props: &Self::Properties) -> WidgetNode;

    /// 处理消息并返回是否需要重绘
    fn update(&self, props: &mut Self::Properties, msg: Self::Message) -> bool;
}

/// 空组件消息
pub enum NoMessage {}

/// 空组件属性
#[derive(Default)]
pub struct NoProperties {}

/// VoidComponent - 什么都不做的组件
pub struct VoidComponent;

impl Component for VoidComponent {
    type Properties = NoProperties;
    type Message = NoMessage;

    fn default_properties() -> Self::Properties {
        NoProperties {}
    }

    fn view(&self, _props: &Self::Properties) -> WidgetNode {
        WidgetNode::Empty
    }

    fn update(&self, _props: &mut Self::Properties, _msg: Self::Message) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_void_component() {
        let comp = VoidComponent;
        let props = VoidComponent::default_properties();
        let _node = comp.view(&props);
    }
}
