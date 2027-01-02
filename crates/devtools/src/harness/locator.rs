//! Semantic-first node locators and resolved widget handles for [`super::TestHarness`].

use std::fmt;

use ironside_core::geometry::{Point, Rect};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticTree};
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::layout::ComputedGeometry;
use serde::{Deserialize, Serialize};

use super::geometry::{preorder_widget_ids, widget_semantic_key};
use super::{HarnessError, KernelAttachment, TestHarness};

/// Semantic-first target selector avoiding brittle pixel-coordinate coupling.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum Locator {
    /// Matches a node by its stable [`SemanticKey`] string (e.g. `"todo/add_btn"`).
    Key { key: String },
    /// Matches the `index`-th node (in preorder) carrying `role`.
    Role {
        role: SemanticRole,
        #[serde(default)]
        index: usize,
    },
    /// Matches the `index`-th node whose semantic label or visible text matches `label`.
    Label {
        label: String,
        #[serde(default)]
        index: usize,
    },
    /// Explicit fallback selector targeting a raw `WidgetId`.
    WidgetId { id: u64 },
}

impl Locator {
    pub fn key(key: impl Into<String>) -> Self {
        Self::Key { key: key.into() }
    }

    pub const fn role(role: SemanticRole) -> Self {
        Self::Role { role, index: 0 }
    }

    pub const fn role_nth(role: SemanticRole, index: usize) -> Self {
        Self::Role { role, index }
    }

    pub fn label(label: impl Into<String>) -> Self {
        Self::Label {
            label: label.into(),
            index: 0,
        }
    }

    pub fn label_nth(label: impl Into<String>, index: usize) -> Self {
        Self::Label {
            label: label.into(),
            index,
        }
    }

    pub fn widget_id(id: WidgetId) -> Self {
        Self::WidgetId { id: id.as_u64() }
    }
}

impl fmt::Display for Locator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key { key } => write!(f, "key:{key}"),
            Self::Role { role, index: 0 } => write!(f, "role:{role:?}"),
            Self::Role { role, index } => write!(f, "role:{role:?}[{index}]"),
            Self::Label { label, index: 0 } => write!(f, "label:{label:?}"),
            Self::Label { label, index } => write!(f, "label:{label:?}[{index}]"),
            Self::WidgetId { id } => write!(f, "widget_id:{id}"),
        }
    }
}

impl From<&Locator> for Locator {
    fn from(value: &Locator) -> Self {
        value.clone()
    }
}

impl From<&str> for Locator {
    fn from(key: &str) -> Self {
        Self::key(key)
    }
}

impl From<&SemanticKey> for Locator {
    fn from(key: &SemanticKey) -> Self {
        Self::key(key.as_str())
    }
}

impl From<SemanticKey> for Locator {
    fn from(key: SemanticKey) -> Self {
        Self::key(key.as_str())
    }
}

impl From<&NodeHandle> for Locator {
    fn from(handle: &NodeHandle) -> Self {
        handle.locator()
    }
}

/// Resolved handle to a mounted UI node combining semantic identity, geometry, and runtime state.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeHandle {
    pub widget_id: WidgetId,
    pub semantic_key: Option<SemanticKey>,
    pub role: Option<SemanticRole>,
    pub label: Option<String>,
    pub value: Option<String>,
    /// Raw layout geometry computed by Taffy before viewport/scroll translation.
    pub geometry: ComputedGeometry,
    /// Viewport-space hit-testable bounding box accounting for ancestor scroll & viewport offset.
    pub bounds: Rect<f32>,
    /// Center point of [`Self::bounds`] used by semantic pointer interactions.
    pub center: Point<f32>,
    pub focused: bool,
    pub disabled: bool,
    pub focusable: bool,
}

impl NodeHandle {
    /// Returns the most stable [`Locator`] representing this node (preferring `SemanticKey`).
    pub fn locator(&self) -> Locator {
        if let Some(key) = &self.semantic_key {
            Locator::key(key.as_str())
        } else if let Some(label) = &self.label {
            Locator::label(label.clone())
        } else {
            Locator::widget_id(self.widget_id)
        }
    }

    pub const fn rect(&self) -> Rect<f32> {
        self.bounds
    }

    pub const fn center(&self) -> Point<f32> {
        self.center
    }
}

impl TestHarness {
    /// Finds a mounted node by its exact [`SemanticKey`] string (e.g. `"todo/add_btn"`).
    pub fn find_by_key(&self, key: &str) -> Option<NodeHandle> {
        let sem_key = SemanticKey::new(key).ok()?;
        let tree = self.runtime.widget_tree()?;
        let sem_tree = self.kernel_semantic_tree();
        let semantic_node = sem_tree.as_ref().and_then(|st| st.get_by_key(&sem_key));

        let mut best: Option<WidgetId> = None;
        for id in preorder_widget_ids(tree) {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            let matches_key = widget.semantic_key() == Some(&sem_key)
                || widget.semantics().is_some_and(|s| s.key == sem_key);
            if matches_key {
                best = match best {
                    None => Some(id),
                    Some(prev) if self.should_prefer_widget(tree, prev, id, widget) => Some(id),
                    some => some,
                };
            }
        }
        let id = best?;
        self.build_handle(tree, id, semantic_node)
    }

    /// Finds all mounted nodes carrying `role` in deterministic preorder.
    pub fn find_by_role(&self, role: SemanticRole) -> Vec<NodeHandle> {
        let Some(tree) = self.runtime.widget_tree() else {
            return Vec::new();
        };
        let sem_tree = self.kernel_semantic_tree();
        let mut results = Vec::new();
        let mut seen_keys: Vec<SemanticKey> = Vec::new();

        for id in preorder_widget_ids(tree) {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            let sem_key = widget_semantic_key(widget);
            let sem_node = sem_key.and_then(|k| sem_tree.as_ref().and_then(|st| st.get_by_key(k)));
            let node_role = widget
                .semantics()
                .map(|s| s.role)
                .or_else(|| sem_node.map(|n| n.role));
            if node_role != Some(role) {
                continue;
            }
            if let Some(key) = sem_key {
                if seen_keys.contains(key) {
                    continue;
                }
                seen_keys.push(key.clone());
                if let Some(handle) = self.find_by_key(key.as_str()) {
                    results.push(handle);
                }
            } else if let Some(handle) = self.build_handle(tree, id, sem_node) {
                results.push(handle);
            }
        }
        results
    }

    /// Returns the first node matching `role`.
    pub fn find_first_by_role(&self, role: SemanticRole) -> Option<NodeHandle> {
        self.find_by_role(role).into_iter().next()
    }

    /// Finds all mounted nodes whose semantic label or rendered text matches `label` in preorder.
    pub fn find_by_label(&self, label: &str) -> Vec<NodeHandle> {
        let Some(tree) = self.runtime.widget_tree() else {
            return Vec::new();
        };
        let sem_tree = self.kernel_semantic_tree();
        let mut results = Vec::new();
        let mut seen_keys: Vec<SemanticKey> = Vec::new();

        // First pass: exact semantic label matches (highest fidelity).
        for id in preorder_widget_ids(tree) {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            let sem_key = widget_semantic_key(widget);
            let sem_node = sem_key.and_then(|k| sem_tree.as_ref().and_then(|st| st.get_by_key(k)));
            let sem_label = widget
                .semantics()
                .and_then(|s| s.label.as_deref())
                .or_else(|| sem_node.and_then(|n| n.label.as_deref()));
            if sem_label == Some(label) {
                if let Some(key) = sem_key {
                    if seen_keys.contains(key) {
                        continue;
                    }
                    seen_keys.push(key.clone());
                    if let Some(handle) = self.find_by_key(key.as_str()) {
                        results.push(handle);
                    }
                } else if let Some(handle) = self.build_handle(tree, id, sem_node) {
                    results.push(handle);
                }
            }
        }

        if !results.is_empty() {
            return results;
        }

        // Fallback pass: exact visible text content (e.g. unkeyed buttons/labels).
        for id in preorder_widget_ids(tree) {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            let text_match = match widget.kind() {
                WidgetKind::Text(t) => t == label || t == &format!("[{label}]"),
                WidgetKind::RichText(spans) => {
                    let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
                    plain == label || plain.trim() == label
                }
                _ => false,
            };
            if text_match {
                let target_id = self.runtime.nearest_focusable(id).unwrap_or(id);
                if results
                    .iter()
                    .any(|h: &NodeHandle| h.widget_id == target_id)
                {
                    continue;
                }
                if let Some(handle) = self.build_handle(tree, target_id, None) {
                    results.push(handle);
                }
            }
        }
        results
    }

    /// Returns the first node matching `label`.
    pub fn find_first_by_label(&self, label: &str) -> Option<NodeHandle> {
        self.find_by_label(label).into_iter().next()
    }

    /// Resolves any [`Locator`] into a live [`NodeHandle`].
    pub fn locate(&self, locator: &Locator) -> Result<NodeHandle, HarnessError> {
        match locator {
            Locator::Key { key } => self.find_by_key(key).ok_or_else(|| HarnessError::NotFound {
                locator: locator.clone(),
            }),
            Locator::Role { role, index } => self
                .find_by_role(*role)
                .into_iter()
                .nth(*index)
                .ok_or_else(|| HarnessError::NotFound {
                    locator: locator.clone(),
                }),
            Locator::Label { label, index } => self
                .find_by_label(label)
                .into_iter()
                .nth(*index)
                .ok_or_else(|| HarnessError::NotFound {
                    locator: locator.clone(),
                }),
            Locator::WidgetId { id } => {
                let tree = self
                    .runtime
                    .widget_tree()
                    .ok_or_else(|| HarnessError::NotFound {
                        locator: locator.clone(),
                    })?;
                let widget_id = WidgetId::new(*id);
                let sem_tree = self.kernel_semantic_tree();
                let sem_node = tree
                    .get(widget_id)
                    .and_then(widget_semantic_key)
                    .and_then(|k| sem_tree.as_ref().and_then(|st| st.get_by_key(k)));
                self.build_handle(tree, widget_id, sem_node)
                    .ok_or_else(|| HarnessError::NotFound {
                        locator: locator.clone(),
                    })
            }
        }
    }

    pub(super) fn kernel_semantic_tree(&self) -> Option<SemanticTree> {
        match &self.kernel {
            KernelAttachment::KernelSurface { sync, .. } => Some(sync.snapshot().semantic_tree),
            KernelAttachment::WidgetSurface { handle, .. } => {
                Some(handle.snapshot().wait().semantic_tree)
            }
            KernelAttachment::None => None,
        }
    }
}
