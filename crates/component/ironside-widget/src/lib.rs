//! Ironside Widget Tree
//!
//! Widget Tree 是 Runtime 管理的组件实例与语义节点结构。

use ironside_types::WidgetId;

/// Widget 节点类型
#[derive(Debug, Clone)]
pub enum WidgetNode {
    /// 空节点
    Empty,
    /// 文本节点
    Text {
        id: WidgetId,
        text: String,
    },
    /// 容器节点（包含子节点）
    Container {
        id: WidgetId,
        children: Vec<WidgetNode>,
    },
    /// 占位节点（用于状态管理）
    Placeholder {
        id: WidgetId,
        key: String,
    },
}

impl WidgetNode {
    /// 获取节点 ID
    pub fn id(&self) -> Option<WidgetId> {
        match self {
            WidgetNode::Empty => None,
            WidgetNode::Text { id, .. } => Some(*id),
            WidgetNode::Container { id, .. } => Some(*id),
            WidgetNode::Placeholder { id, .. } => Some(*id),
        }
    }

    /// 设置节点 ID
    pub fn with_id(self, id: WidgetId) -> Self {
        match self {
            WidgetNode::Empty => WidgetNode::Empty,
            WidgetNode::Text { text, .. } => WidgetNode::Text { id, text },
            WidgetNode::Container { children, .. } => WidgetNode::Container { id, children },
            WidgetNode::Placeholder { key, .. } => WidgetNode::Placeholder { id, key },
        }
    }
}

/// Widget 树的根节点
#[derive(Debug, Clone)]
pub struct WidgetTree {
    root: WidgetNode,
}

impl WidgetTree {
    /// 创建新的 Widget Tree
    pub fn new(root: WidgetNode) -> Self {
        Self { root }
    }

    /// 获取根节点
    pub fn root(&self) -> &WidgetNode {
        &self.root
    }

    /// 获取根节点的可变引用
    pub fn root_mut(&mut self) -> &mut WidgetNode {
        &mut self.root
    }
}

impl From<WidgetNode> for WidgetTree {
    fn from(node: WidgetNode) -> Self {
        Self::new(node)
    }
}
