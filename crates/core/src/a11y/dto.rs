use serde::{Deserialize, Serialize};

use crate::agent::Revision;
use crate::geometry::Rect;
use crate::semantic::SemanticKey;

use super::{
    A11yActionKind, A11yNodeId, AccessibilityTree, AccessibilityTreeUpdate, AccessibleNode,
    LiveAnnouncement, Role, State,
};

/// Platform-agnostic serializable accessibility node DTO for mobile / HarmonyOS / FFI bridges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11yNodeDto {
    pub id: A11yNodeId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_key: Option<SemanticKey>,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub state: State,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<A11yNodeId>,
    pub bounds: Rect<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supported_actions: Vec<A11yActionKind>,
}

impl From<&AccessibleNode> for A11yNodeDto {
    fn from(node: &AccessibleNode) -> Self {
        Self {
            id: node.id,
            semantic_key: node.semantic_key.clone(),
            role: node.role,
            label: node.label.clone(),
            value: node.value.clone(),
            description: node.description.clone(),
            state: node.state.clone(),
            children: node.child_ids.clone(),
            bounds: node.bounds,
            supported_actions: node.supported_actions.clone(),
        }
    }
}

/// Full accessibility tree snapshot DTO for cross-boundary bridges (iOS / Android / HarmonyOS).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11ySnapshotDto {
    pub revision: Revision,
    pub scale_factor: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_id: Option<A11yNodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_id: Option<A11yNodeId>,
    pub nodes: Vec<A11yNodeDto>,
}

impl From<&AccessibilityTree> for A11ySnapshotDto {
    fn from(tree: &AccessibilityTree) -> Self {
        Self {
            revision: tree.revision,
            scale_factor: tree.scale_factor,
            root_id: tree.root_id,
            focus_id: tree.focus_id,
            nodes: tree.nodes.iter().map(A11yNodeDto::from).collect(),
        }
    }
}

/// Incremental accessibility tree delta DTO for cross-boundary bridges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11yTreeUpdateDto {
    pub revision: Revision,
    pub is_full_tree: bool,
    pub scale_factor: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_id: Option<A11yNodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_id: Option<A11yNodeId>,
    pub focus_changed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updated_nodes: Vec<A11yNodeDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_nodes: Vec<A11yNodeId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_announcements: Vec<LiveAnnouncement>,
}

impl From<&AccessibilityTreeUpdate> for A11yTreeUpdateDto {
    fn from(update: &AccessibilityTreeUpdate) -> Self {
        Self {
            revision: update.revision,
            is_full_tree: update.is_full_tree,
            scale_factor: update.scale_factor,
            root_id: update.root_id,
            focus_id: update.focus_id,
            focus_changed: update.focus_changed,
            updated_nodes: update.updated_nodes.iter().map(A11yNodeDto::from).collect(),
            removed_nodes: update.removed_nodes.clone(),
            live_announcements: update.live_announcements.clone(),
        }
    }
}

/// Typed assistive action payload passed from screen readers or mobile shells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum A11yActionPayload {
    Text { value: String },
    Numeric { value: f64 },
}

/// Platform-agnostic assistive action request routed into `AgentKernel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11yActionRequestDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<A11yNodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_key: Option<SemanticKey>,
    pub action: A11yActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<A11yActionPayload>,
}

impl A11yActionRequestDto {
    pub fn by_id(target_id: A11yNodeId, action: A11yActionKind) -> Self {
        Self {
            target_id: Some(target_id),
            target_key: None,
            action,
            payload: None,
        }
    }

    pub fn by_key(target_key: SemanticKey, action: A11yActionKind) -> Self {
        Self {
            target_id: None,
            target_key: Some(target_key),
            action,
            payload: None,
        }
    }

    pub fn with_text(mut self, value: impl Into<String>) -> Self {
        self.payload = Some(A11yActionPayload::Text {
            value: value.into(),
        });
        self
    }

    pub fn with_numeric(mut self, value: f64) -> Self {
        self.payload = Some(A11yActionPayload::Numeric { value });
        self
    }
}
