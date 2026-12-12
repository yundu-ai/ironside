//! Ironside 无障碍系统
//!
//! 无障碍语义模型与平台桥接。

use ironside_types::WidgetId;

/// 无障碍角色
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Button,
    CheckBox,
    TextField,
    Label,
    TextInput,
    Text,
    Image,
    Link,
    List,
    ListItem,
    Menu,
    MenuItem,
    Tab,
    TabList,
    TabPanel,
    Tree,
    TreeItem,
    Grid,
    Row,
    Cell,
    Separator,
    Slider,
    ProgressBar,
    Spinner,
    Switch,
    Radio,
    RadioGroup,
    Combobox,
    TreeGrid,
    TreeTable,
    GridCell,
    ColumnHeader,
    RowHeader,
    Window,
    None,
    Unknown,
}

/// 无障碍状态
#[derive(Debug, Clone, Default)]
pub struct State {
    pub selected: bool,
    pub pressed: bool,
    pub checked: Option<bool>,
    pub disabled: bool,
    pub expanded: Option<bool>,
    pub focused: bool,
    pub modal: bool,
    pub readonly: bool,
}

/// 无障碍节点
#[derive(Debug, Clone)]
pub struct AccessibleNode {
    pub widget_id: WidgetId,
    pub role: Role,
    pub label: Option<String>,
    pub value: Option<String>,
    pub description: Option<String>,
    pub state: State,
    pub children: Vec<WidgetId>,
    pub bounds: Rect,
}

/// 无障碍树
#[derive(Debug, Clone)]
pub struct AccessibilityTree {
    pub root: Option<AccessibleNode>,
    pub nodes: Vec<AccessibleNode>,
}

impl AccessibilityTree {
    /// 创建新的无障碍树
    pub fn new() -> Self {
        Self {
            root: None,
            nodes: Vec::new(),
        }
    }

    /// 添加节点
    pub fn add_node(&mut self, node: AccessibleNode) {
        self.nodes.push(node);
    }

    /// 设置根节点
    pub fn set_root(&mut self, widget_id: WidgetId) {
        self.root = Some(AccessibleNode {
            widget_id,
            role: Role::Window,
            label: None,
            value: None,
            description: None,
            state: State::default(),
            children: Vec::new(),
            bounds: Rect::zero(),
        });
    }
}

impl Default for AccessibilityTree {
    fn default() -> Self {
        Self::new()
    }
}

use ironside_geometry::Rect;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_accessibility_tree() {
        let mut tree = AccessibilityTree::new();
        tree.add_node(AccessibleNode {
            widget_id: WidgetId(1),
            role: Role::Button,
            label: Some("Click me".to_string()),
            value: None,
            description: None,
            state: State::default(),
            children: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 100.0, 30.0),
        });
        assert_eq!(tree.nodes.len(), 1);
    }
}
