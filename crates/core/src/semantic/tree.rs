use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use super::key::{NodeId, SemanticKey, SemanticKeyError};
use super::node::{SemanticNode, SemanticNodeDraft};

/// 构造或校验 `SemanticTree` 时的错误类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticTreeError {
    EmptyTree,
    InvalidKey(SemanticKeyError),
    DuplicateKey(String),
    DuplicateNodeId(NodeId),
    MissingRoot(NodeId),
    UnknownParent(NodeId),
    UnknownChild {
        parent: NodeId,
        child: NodeId,
    },
    DuplicateChild {
        parent: NodeId,
        child: NodeId,
    },
    SharedChild {
        child: NodeId,
        first_parent: NodeId,
        second_parent: NodeId,
    },
    ParentMismatch {
        node: NodeId,
        expected: Option<NodeId>,
        actual: Option<NodeId>,
    },
    UnreachableNode(NodeId),
    MismatchedNodeKey {
        map_key: NodeId,
        node_id: NodeId,
    },
    CycleDetected(NodeId),
}

impl fmt::Display for SemanticTreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTree => write!(f, "semantic tree must have a root node"),
            Self::InvalidKey(err) => write!(f, "{err}"),
            Self::DuplicateKey(key) => write!(f, "duplicate semantic key `{key}`"),
            Self::DuplicateNodeId(id) => write!(f, "duplicate semantic node id `{id}`"),
            Self::MissingRoot(id) => write!(f, "root node `{id}` is missing from semantic tree"),
            Self::UnknownParent(id) => write!(f, "parent node `{id}` does not exist"),
            Self::UnknownChild { parent, child } => {
                write!(f, "node `{parent}` references unknown child `{child}`")
            }
            Self::DuplicateChild { parent, child } => {
                write!(f, "node `{parent}` lists duplicate child `{child}`")
            }
            Self::SharedChild {
                child,
                first_parent,
                second_parent,
            } => write!(
                f,
                "node `{child}` is referenced by multiple parents (`{first_parent}` and `{second_parent}`)"
            ),
            Self::ParentMismatch {
                node,
                expected,
                actual,
            } => write!(
                f,
                "node `{node}` has inconsistent parent pointer: expected `{expected:?}`, found `{actual:?}`"
            ),
            Self::UnreachableNode(id) => {
                write!(f, "node `{id}` is not reachable from semantic tree root")
            }
            Self::MismatchedNodeKey { map_key, node_id } => {
                write!(
                    f,
                    "semantic tree map key `{map_key}` does not match node id `{node_id}`"
                )
            }
            Self::CycleDetected(id) => write!(f, "cycle detected in semantic tree at `{id}`"),
        }
    }
}

impl std::error::Error for SemanticTreeError {}

impl From<SemanticKeyError> for SemanticTreeError {
    fn from(value: SemanticKeyError) -> Self {
        Self::InvalidKey(value)
    }
}

/// 与布局和具体 `Renderer` 解耦的统一语义真相源。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticTree {
    root: NodeId,
    nodes: BTreeMap<NodeId, SemanticNode>,
    #[serde(skip)]
    key_index: BTreeMap<SemanticKey, NodeId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSemanticTree {
    root: NodeId,
    nodes: BTreeMap<NodeId, SemanticNode>,
}

impl<'de> Deserialize<'de> for SemanticTree {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawSemanticTree::deserialize(deserializer)?;
        for (&map_key, node) in &raw.nodes {
            if map_key != node.id {
                return Err(serde::de::Error::custom(
                    SemanticTreeError::MismatchedNodeKey {
                        map_key,
                        node_id: node.id,
                    },
                ));
            }
        }
        Self::from_nodes(raw.root, raw.nodes.into_values()).map_err(serde::de::Error::custom)
    }
}

impl SemanticTree {
    /// 从根节点与节点集合校验并构造 `SemanticTree`。
    pub fn from_nodes(
        root: NodeId,
        nodes_iter: impl IntoIterator<Item = SemanticNode>,
    ) -> Result<Self, SemanticTreeError> {
        let mut nodes = BTreeMap::new();
        let mut key_index = BTreeMap::new();

        for node in nodes_iter {
            if nodes.contains_key(&node.id) {
                return Err(SemanticTreeError::DuplicateNodeId(node.id));
            }
            if key_index.insert(node.key.clone(), node.id).is_some() {
                return Err(SemanticTreeError::DuplicateKey(node.key.to_string()));
            }
            nodes.insert(node.id, node);
        }

        if nodes.is_empty() {
            return Err(SemanticTreeError::EmptyTree);
        }
        let Some(root_node) = nodes.get(&root) else {
            return Err(SemanticTreeError::MissingRoot(root));
        };
        if root_node.parent.is_some() {
            return Err(SemanticTreeError::ParentMismatch {
                node: root,
                expected: None,
                actual: root_node.parent,
            });
        }

        let mut claimed_parent: HashMap<NodeId, NodeId> = HashMap::with_capacity(nodes.len());
        for node in nodes.values() {
            let mut seen_children = HashSet::with_capacity(node.children.len());
            for &child_id in &node.children {
                let Some(child) = nodes.get(&child_id) else {
                    return Err(SemanticTreeError::UnknownChild {
                        parent: node.id,
                        child: child_id,
                    });
                };
                if !seen_children.insert(child_id) {
                    return Err(SemanticTreeError::DuplicateChild {
                        parent: node.id,
                        child: child_id,
                    });
                }
                if child_id == root {
                    return Err(SemanticTreeError::CycleDetected(root));
                }
                if let Some(first_parent) = claimed_parent.insert(child_id, node.id) {
                    return Err(SemanticTreeError::SharedChild {
                        child: child_id,
                        first_parent,
                        second_parent: node.id,
                    });
                }
                if child.parent != Some(node.id) {
                    return Err(SemanticTreeError::ParentMismatch {
                        node: child_id,
                        expected: Some(node.id),
                        actual: child.parent,
                    });
                }
            }
        }

        let mut visited = HashSet::with_capacity(nodes.len());
        let mut stack = HashSet::new();
        detect_cycle(root, &nodes, &mut visited, &mut stack)?;

        if visited.len() != nodes.len() {
            if let Some(&orphan) = nodes.keys().find(|id| !visited.contains(id)) {
                return Err(SemanticTreeError::UnreachableNode(orphan));
            }
        }

        Ok(Self {
            root,
            nodes,
            key_index,
        })
    }

    /// 返回根节点 `NodeId`。
    pub const fn root_id(&self) -> NodeId {
        self.root
    }

    /// 按内部 `NodeId` 读取节点。
    pub fn get(&self, id: NodeId) -> Option<&SemanticNode> {
        self.nodes.get(&id)
    }

    /// 按稳定 `SemanticKey` 查找节点。
    pub fn get_by_key(&self, key: &SemanticKey) -> Option<&SemanticNode> {
        let id = self.key_index.get(key).copied().or_else(|| {
            self.nodes
                .values()
                .find(|node| &node.key == key)
                .map(|node| node.id)
        })?;
        self.nodes.get(&id)
    }

    /// 按 `NodeId` 有序遍历全部节点。
    pub fn nodes(&self) -> &BTreeMap<NodeId, SemanticNode> {
        &self.nodes
    }

    /// 返回节点总数。
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 判断树是否为空。
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 重建反序列化后的 `SemanticKey` 索引并校验完整性。
    pub fn validate_and_reindex(&mut self) -> Result<(), SemanticTreeError> {
        let rebuilt = Self::from_nodes(self.root, self.nodes.values().cloned())?;
        *self = rebuilt;
        Ok(())
    }
}

fn detect_cycle(
    current: NodeId,
    nodes: &BTreeMap<NodeId, SemanticNode>,
    visited: &mut HashSet<NodeId>,
    stack: &mut HashSet<NodeId>,
) -> Result<(), SemanticTreeError> {
    if !stack.insert(current) {
        return Err(SemanticTreeError::CycleDetected(current));
    }
    if visited.insert(current)
        && let Some(node) = nodes.get(&current)
    {
        for &child in &node.children {
            detect_cycle(child, nodes, visited, stack)?;
        }
    }
    stack.remove(&current);
    Ok(())
}

/// 声明式 `SemanticTree` 构建器，自动分配有序 `NodeId` 并实时拒绝重复 `SemanticKey`。
#[derive(Debug, Default)]
pub struct SemanticTreeBuilder {
    next_id: u64,
    root: Option<NodeId>,
    nodes: BTreeMap<NodeId, SemanticNode>,
    keys: HashSet<SemanticKey>,
}

impl SemanticTreeBuilder {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            root: None,
            nodes: BTreeMap::new(),
            keys: HashSet::new(),
        }
    }

    /// 添加根节点并返回其 `NodeId`。
    pub fn set_root(&mut self, draft: SemanticNodeDraft) -> Result<NodeId, SemanticTreeError> {
        let id = self.insert_node(None, draft)?;
        self.root = Some(id);
        Ok(id)
    }

    /// 在指定父节点下追加子节点并返回其 `NodeId`。
    pub fn add_child(
        &mut self,
        parent: NodeId,
        draft: SemanticNodeDraft,
    ) -> Result<NodeId, SemanticTreeError> {
        if !self.nodes.contains_key(&parent) {
            return Err(SemanticTreeError::UnknownParent(parent));
        }
        let id = self.insert_node(Some(parent), draft)?;
        if let Some(parent_node) = self.nodes.get_mut(&parent) {
            parent_node.children.push(id);
        }
        Ok(id)
    }

    /// 完成构建并校验整棵树。
    pub fn build(self) -> Result<SemanticTree, SemanticTreeError> {
        let root = self.root.ok_or(SemanticTreeError::EmptyTree)?;
        SemanticTree::from_nodes(root, self.nodes.into_values())
    }

    fn insert_node(
        &mut self,
        parent: Option<NodeId>,
        draft: SemanticNodeDraft,
    ) -> Result<NodeId, SemanticTreeError> {
        if !self.keys.insert(draft.key.clone()) {
            return Err(SemanticTreeError::DuplicateKey(draft.key.to_string()));
        }
        let id = NodeId::new(self.next_id);
        self.next_id += 1;
        let node = SemanticNode {
            id,
            key: draft.key,
            parent,
            role: draft.role,
            label: draft.label,
            value: draft.value,
            description: draft.description,
            state: draft.state,
            payload: draft.payload,
            actions: draft.actions,
            children: Vec::new(),
        };
        self.nodes.insert(id, node);
        Ok(id)
    }
}
