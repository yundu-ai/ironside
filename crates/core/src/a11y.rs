//! Ironside 无障碍系统
//!
//! 遵循 ADR-0013：无障碍树是从统一 `SemanticTree` 确定性派生的投影视图，
//! 确保人类读屏工具与 AI Agent 感知到完全一致的角色、标签、值与交互状态。

use std::collections::BTreeMap;

use crate::geometry::Rect;
use crate::semantic::{SemanticKey, SemanticNode, SemanticRole, SemanticState, SemanticTree};
use crate::types::WidgetId;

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
    Region,
    Banner,
    ContentInfo,
    Navigation,
    Main,
    Complementary,
    Article,
    Figure,
    Form,
    Dialog,
    AlertDialog,
    Tooltip,
    Group,
    None,
    Unknown,
}

impl Role {
    /// 将统一 `SemanticRole` 确定性映射为系统无障碍 `Role`。
    pub const fn from_semantic_role(role: SemanticRole) -> Self {
        match role {
            SemanticRole::Document => Self::Window,
            SemanticRole::Button | SemanticRole::Disclosure => Self::Button,
            SemanticRole::Checkbox => Self::CheckBox,
            SemanticRole::TextInput => Self::TextInput,
            SemanticRole::TextArea
            | SemanticRole::DateTime
            | SemanticRole::Color
            | SemanticRole::FilePicker
            | SemanticRole::SpinButton => Self::TextField,
            SemanticRole::Text
            | SemanticRole::Paragraph
            | SemanticRole::Code
            | SemanticRole::Pre
            | SemanticRole::Quote
            | SemanticRole::Emphasis
            | SemanticRole::Strong
            | SemanticRole::Time
            | SemanticRole::Badge
            | SemanticRole::Figcaption => Self::Text,
            SemanticRole::Heading | SemanticRole::Status | SemanticRole::Alert => Self::Label,
            SemanticRole::Image
            | SemanticRole::Video
            | SemanticRole::Audio
            | SemanticRole::MediaTrack
            | SemanticRole::VectorGraphic
            | SemanticRole::Canvas => Self::Image,
            SemanticRole::Link => Self::Link,
            SemanticRole::List | SemanticRole::DescriptionList => Self::List,
            SemanticRole::ListItem | SemanticRole::Option => Self::ListItem,
            SemanticRole::Menu => Self::Menu,
            SemanticRole::MenuItem => Self::MenuItem,
            SemanticRole::Tab => Self::Tab,
            SemanticRole::TabList => Self::TabList,
            SemanticRole::TabPanel => Self::TabPanel,
            SemanticRole::Tree => Self::Tree,
            SemanticRole::TreeItem => Self::TreeItem,
            SemanticRole::Grid | SemanticRole::Table => Self::Grid,
            SemanticRole::Row => Self::Row,
            SemanticRole::Cell => Self::Cell,
            SemanticRole::ColumnHeader => Self::ColumnHeader,
            SemanticRole::RowHeader => Self::RowHeader,
            SemanticRole::Separator => Self::Separator,
            SemanticRole::Slider => Self::Slider,
            SemanticRole::Progress | SemanticRole::Meter => Self::ProgressBar,
            SemanticRole::Switch => Self::Switch,
            SemanticRole::Radio => Self::Radio,
            SemanticRole::Select | SemanticRole::Combobox => Self::Combobox,
            SemanticRole::Region | SemanticRole::Section => Self::Region,
            SemanticRole::Header => Self::Banner,
            SemanticRole::Footer => Self::ContentInfo,
            SemanticRole::Nav => Self::Navigation,
            SemanticRole::Main => Self::Main,
            SemanticRole::Aside => Self::Complementary,
            SemanticRole::Article => Self::Article,
            SemanticRole::Figure => Self::Figure,
            SemanticRole::Form => Self::Form,
            SemanticRole::Dialog | SemanticRole::Popover => Self::Dialog,
            SemanticRole::AlertDialog => Self::AlertDialog,
            SemanticRole::Tooltip => Self::Tooltip,
            SemanticRole::NativeIsland | SemanticRole::Custom => Self::Group,
        }
    }
}

/// 无障碍状态
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

impl From<&SemanticState> for State {
    fn from(state: &SemanticState) -> Self {
        Self {
            selected: state.selected,
            pressed: false,
            checked: state.checked,
            disabled: state.disabled,
            expanded: state.expanded,
            focused: state.focused,
            modal: state.modal,
            readonly: state.readonly,
        }
    }
}

/// 无障碍节点
#[derive(Debug, Clone, PartialEq)]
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

impl AccessibleNode {
    /// 从单个 `SemanticNode` 投影构造无障碍节点（媒体/图形载荷自动回落为可读描述）。
    pub fn from_semantic_node(node: &SemanticNode) -> Self {
        let fallback = node.fallback_summary();
        let description = node.description.clone().or(fallback);
        Self {
            widget_id: WidgetId(node.id.value()),
            role: Role::from_semantic_role(node.role),
            label: node.label.clone(),
            value: node.value.clone(),
            description,
            state: State::from(&node.state),
            children: node
                .children
                .iter()
                .map(|id| WidgetId(id.value()))
                .collect(),
            bounds: Rect::zero(),
        }
    }
}

/// 无障碍树
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityTree {
    pub root: Option<AccessibleNode>,
    pub nodes: Vec<AccessibleNode>,
    semantic_keys: BTreeMap<u64, SemanticKey>,
}

impl AccessibilityTree {
    /// 创建新的无障碍树
    pub fn new() -> Self {
        Self {
            root: None,
            nodes: Vec::new(),
            semantic_keys: BTreeMap::new(),
        }
    }

    /// 从统一 `SemanticTree` 确定性投影生成无障碍树。
    pub fn from_semantic_tree(tree: &SemanticTree) -> Self {
        let mut a11y = Self::new();
        for node in tree.nodes().values() {
            let projected = AccessibleNode::from_semantic_node(node);
            a11y.semantic_keys
                .insert(projected.widget_id.0, node.key.clone());
            if node.id == tree.root_id() {
                a11y.root = Some(projected.clone());
            }
            a11y.nodes.push(projected);
        }
        a11y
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

    /// 反查投影节点对应的稳定 `SemanticKey`。
    pub fn semantic_key_of(&self, widget_id: WidgetId) -> Option<&SemanticKey> {
        self.semantic_keys.get(&widget_id.0)
    }

    /// 按稳定 `SemanticKey` 查找投影后的无障碍节点。
    pub fn get_by_semantic_key(&self, key: &SemanticKey) -> Option<&AccessibleNode> {
        let widget_id = self
            .semantic_keys
            .iter()
            .find_map(|(&id, k)| (k == key).then_some(WidgetId(id)))?;
        self.nodes.iter().find(|node| node.widget_id == widget_id)
    }
}

impl Default for AccessibilityTree {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::{SemanticNodeDraft, SemanticTreeBuilder};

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

    #[test]
    fn projects_accessibility_tree_from_semantic_tree() {
        let mut builder = SemanticTreeBuilder::new();
        let root = builder
            .set_root(
                SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                    .with_label("Demo"),
            )
            .unwrap();
        let btn_state = SemanticState {
            focused: true,
            ..SemanticState::default()
        };
        builder
            .add_child(
                root,
                SemanticNodeDraft::new(
                    SemanticKey::new("app/submit").unwrap(),
                    SemanticRole::Button,
                )
                .with_label("Submit")
                .with_state(btn_state),
            )
            .unwrap();

        let semantic_tree = builder.build().unwrap();
        let a11y = AccessibilityTree::from_semantic_tree(&semantic_tree);
        assert_eq!(a11y.root.as_ref().map(|r| r.role), Some(Role::Window));
        let submit = a11y
            .get_by_semantic_key(&SemanticKey::new("app/submit").unwrap())
            .expect("projected submit node");
        assert_eq!(submit.role, Role::Button);
        assert_eq!(submit.label.as_deref(), Some("Submit"));
        assert!(submit.state.focused);
    }
}
