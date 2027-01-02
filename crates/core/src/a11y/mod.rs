//! Deterministic accessibility projection, stable `SemanticKey`-derived node IDs,
//! minimal incremental tree updates, and platform-agnostic DTOs derived from [`SemanticTree`].

mod diff;
mod dto;
mod patch;
mod preferences;
mod projection;
mod synthetic;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::agent::Revision;
use crate::geometry::Rect;
use crate::semantic::{
    LiveRegionPoliteness, SemanticKey, SemanticNode, SemanticRole, SemanticState, SemanticTree,
};
use crate::types::WidgetId;

pub use diff::{AccessibilityTreeUpdate, LiveAnnouncement};
pub use dto::{
    A11yActionPayload, A11yActionRequestDto, A11yNodeDto, A11ySnapshotDto, A11yTreeUpdateDto,
};
pub use patch::{IncrementalA11yTracker, apply_a11y_update};
pub use preferences::{
    AccessibilityPreferences, FONT_SCALE_MAX, FONT_SCALE_MIN, ForcedColorPalette,
    HIGH_CONTRAST_FOCUS_RING_LP,
};
pub use projection::{
    A11yProjectionInput, APPROVALS_ROOT_KEY, NOTICE_KEY, approval_action_key, approval_item_key,
    parse_approval_action_key,
};

/// Stable non-zero accessibility node identifier deterministically derived from [`SemanticKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct A11yNodeId(pub u64);

impl A11yNodeId {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    /// Returns the raw non-zero numeric identifier.
    pub const fn value(self) -> u64 {
        self.0
    }

    /// Deterministically hashes `key` via 64-bit FNV-1a, folding `0` to `1`.
    pub fn from_semantic_key(key: &SemanticKey) -> Self {
        Self::from_key_str(key.as_str())
    }

    /// Deterministically hashes a semantic key string via 64-bit FNV-1a, folding `0` to `1`.
    pub fn from_key_str(key: &str) -> Self {
        let mut h = Self::FNV_OFFSET_BASIS;
        for &b in key.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(Self::FNV_PRIME);
        }
        Self(if h == 0 { 1 } else { h })
    }

    /// Advances to the next non-zero probe slot when resolving rare hash collisions.
    pub const fn next_probe(self) -> Self {
        let next = self.0.wrapping_add(1);
        Self(if next == 0 { 1 } else { next })
    }
}

/// Platform-agnostic assistive action vocabulary routed into `AgentKernel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum A11yActionKind {
    Focus,
    Blur,
    Click,
    SetValue,
    Increment,
    Decrement,
    Expand,
    Collapse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Button,
    CheckBox,
    TextField,
    Label,
    TextInput,
    Text,
    Heading,
    Paragraph,
    Code,
    Blockquote,
    Image,
    Video,
    Audio,
    GraphicsObject,
    Canvas,
    Link,
    List,
    ListItem,
    Menu,
    MenuItem,
    Tab,
    TabList,
    TabPanel,
    Disclosure,
    Status,
    Alert,
    Tree,
    TreeItem,
    Table,
    Grid,
    Row,
    Cell,
    Separator,
    Slider,
    SpinButton,
    ProgressBar,
    Meter,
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
    /// Maps every [`SemanticRole`] across all 8 standard semantic families to a precise [`Role`].
    pub const fn from_semantic_role(role: SemanticRole) -> Self {
        match role {
            SemanticRole::Document => Self::Window,
            SemanticRole::Header => Self::Banner,
            SemanticRole::Footer => Self::ContentInfo,
            SemanticRole::Nav => Self::Navigation,
            SemanticRole::Main => Self::Main,
            SemanticRole::Aside => Self::Complementary,
            SemanticRole::Heading => Self::Heading,
            SemanticRole::Paragraph => Self::Paragraph,
            SemanticRole::Region | SemanticRole::Section => Self::Region,
            SemanticRole::Article => Self::Article,
            SemanticRole::Figure => Self::Figure,
            SemanticRole::Figcaption => Self::Label,
            SemanticRole::Separator => Self::Separator,

            SemanticRole::Text
            | SemanticRole::Emphasis
            | SemanticRole::Strong
            | SemanticRole::Time
            | SemanticRole::Badge => Self::Text,
            SemanticRole::Code | SemanticRole::Pre => Self::Code,
            SemanticRole::Quote => Self::Blockquote,
            SemanticRole::Link => Self::Link,

            SemanticRole::List | SemanticRole::DescriptionList => Self::List,
            SemanticRole::ListItem | SemanticRole::Option => Self::ListItem,
            SemanticRole::Table => Self::Table,
            SemanticRole::Grid => Self::Grid,
            SemanticRole::Row => Self::Row,
            SemanticRole::Cell => Self::Cell,
            SemanticRole::ColumnHeader => Self::ColumnHeader,
            SemanticRole::RowHeader => Self::RowHeader,
            SemanticRole::Tree => Self::Tree,
            SemanticRole::TreeItem => Self::TreeItem,

            SemanticRole::Form => Self::Form,
            SemanticRole::Button => Self::Button,
            SemanticRole::TextInput => Self::TextInput,
            SemanticRole::TextArea
            | SemanticRole::DateTime
            | SemanticRole::Color
            | SemanticRole::FilePicker => Self::TextField,
            SemanticRole::Checkbox => Self::CheckBox,
            SemanticRole::Radio => Self::Radio,
            SemanticRole::Switch => Self::Switch,
            SemanticRole::Select | SemanticRole::Combobox => Self::Combobox,
            SemanticRole::Slider => Self::Slider,
            SemanticRole::SpinButton => Self::SpinButton,
            SemanticRole::Progress => Self::ProgressBar,
            SemanticRole::Meter => Self::Meter,

            SemanticRole::Dialog | SemanticRole::Popover => Self::Dialog,
            SemanticRole::AlertDialog => Self::AlertDialog,
            SemanticRole::Tooltip => Self::Tooltip,
            SemanticRole::Menu => Self::Menu,
            SemanticRole::MenuItem => Self::MenuItem,
            SemanticRole::TabList => Self::TabList,
            SemanticRole::Tab => Self::Tab,
            SemanticRole::TabPanel => Self::TabPanel,
            SemanticRole::Disclosure => Self::Disclosure,
            SemanticRole::Status => Self::Status,
            SemanticRole::Alert => Self::Alert,

            SemanticRole::Image => Self::Image,
            SemanticRole::Video => Self::Video,
            SemanticRole::Audio => Self::Audio,
            SemanticRole::MediaTrack => Self::Status,

            SemanticRole::VectorGraphic => Self::GraphicsObject,
            SemanticRole::Canvas => Self::Canvas,

            SemanticRole::NativeIsland | SemanticRole::Custom => Self::Group,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub pressed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub modal: bool,
    #[serde(default)]
    pub readonly: bool,
    #[serde(default)]
    pub busy: bool,
    #[serde(default)]
    pub live_region: LiveRegionPoliteness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_level: Option<u8>,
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
            busy: state.busy,
            live_region: state.live_region,
            heading_level: state.heading_level,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessibleNode {
    pub id: A11yNodeId,
    pub widget_id: WidgetId,
    pub semantic_key: Option<SemanticKey>,
    pub role: Role,
    pub label: Option<String>,
    pub value: Option<String>,
    pub description: Option<String>,
    pub state: State,
    pub children: Vec<WidgetId>,
    pub child_ids: Vec<A11yNodeId>,
    pub bounds: Rect,
    pub supported_actions: Vec<A11yActionKind>,
}

impl AccessibleNode {
    /// Projects a single [`SemanticNode`] in isolation using its deterministic [`A11yNodeId`].
    pub fn from_semantic_node(node: &SemanticNode) -> Self {
        let id = A11yNodeId::from_semantic_key(&node.key);
        let fallback = node.fallback_summary();
        let description = node.description.clone().or(fallback);
        Self {
            id,
            widget_id: WidgetId(id.0),
            semantic_key: Some(node.key.clone()),
            role: Role::from_semantic_role(node.role),
            label: node.label.clone(),
            value: node.value.clone(),
            description,
            state: State::from(&node.state),
            children: Vec::new(),
            child_ids: Vec::new(),
            bounds: Rect::zero(),
            supported_actions: synthetic::derive_supported_actions(node),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityTree {
    pub revision: Revision,
    pub scale_factor: f32,
    pub root_id: Option<A11yNodeId>,
    pub focus_id: Option<A11yNodeId>,
    pub root: Option<AccessibleNode>,
    pub nodes: Vec<AccessibleNode>,
    semantic_keys: BTreeMap<A11yNodeId, SemanticKey>,
    key_to_id: BTreeMap<SemanticKey, A11yNodeId>,
}

impl AccessibilityTree {
    pub fn new() -> Self {
        Self {
            revision: Revision::new(0),
            scale_factor: 1.0,
            root_id: None,
            focus_id: None,
            root: None,
            nodes: Vec::new(),
            semantic_keys: BTreeMap::new(),
            key_to_id: BTreeMap::new(),
        }
    }

    /// Projects a [`SemanticTree`] directly with default revision `0`, scale `1.0`, and zero bounds.
    pub fn from_semantic_tree(tree: &SemanticTree) -> Self {
        Self::project(A11yProjectionInput::new(tree))
    }

    pub fn add_node(&mut self, node: AccessibleNode) {
        if let Some(key) = &node.semantic_key {
            self.semantic_keys.insert(node.id, key.clone());
            self.key_to_id.insert(key.clone(), node.id);
        }
        self.nodes.push(node);
    }

    pub fn set_root(&mut self, widget_id: WidgetId) {
        let id = A11yNodeId(if widget_id.0 == 0 { 1 } else { widget_id.0 });
        self.root_id = Some(id);
        self.root = Some(AccessibleNode {
            id,
            widget_id,
            semantic_key: None,
            role: Role::Window,
            label: None,
            value: None,
            description: None,
            state: State::default(),
            children: Vec::new(),
            child_ids: Vec::new(),
            bounds: Rect::zero(),
            supported_actions: Vec::new(),
        });
    }

    pub fn node_by_id(&self, id: A11yNodeId) -> Option<&AccessibleNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn id_for_key(&self, key: &SemanticKey) -> Option<A11yNodeId> {
        self.key_to_id.get(key).copied()
    }

    pub fn semantic_key_of_id(&self, id: A11yNodeId) -> Option<&SemanticKey> {
        self.semantic_keys.get(&id)
    }

    pub fn semantic_key_of(&self, widget_id: WidgetId) -> Option<&SemanticKey> {
        self.semantic_keys.get(&A11yNodeId(widget_id.0))
    }

    pub fn get_by_semantic_key(&self, key: &SemanticKey) -> Option<&AccessibleNode> {
        let id = self.id_for_key(key)?;
        self.node_by_id(id)
    }
}

impl Default for AccessibilityTree {
    fn default() -> Self {
        Self::new()
    }
}
