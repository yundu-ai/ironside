use std::collections::{BTreeMap, BTreeSet};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionOutcome, ActionRequest, Actor, ApprovalId, ApprovalRecord,
    ApprovalStatus, DispatchOutcome, LogicalTick, Revision, SemanticSubtree, SemanticSummary,
    SubtreeQuery, SummaryNode,
};
use ironside_core::semantic::{NativeIslandData, NodeId, SemanticKey, SemanticNode, SemanticTree};
use serde_json::json;

use crate::error::HostBridgeError;

use super::bridge::PluginHostBridge;

/// In-memory `PluginHostBridge` for headless tests, simulating semantic queries, action dispatch,
/// approvals, lease conflicts, and native islands.
#[derive(Debug, Clone)]
pub struct InMemoryHostBridge {
    tree: Option<SemanticTree>,
    revision: Revision,
    actions: BTreeMap<String, ActionDescriptor>,
    approval_required_actions: BTreeSet<String>,
    dispatched: Vec<ActionRequest>,
    islands: BTreeMap<SemanticKey, NativeIslandData>,
    active_leases: BTreeMap<SemanticKey, Actor>,
    next_approval_id: u64,
    pending_approvals: usize,
}

impl Default for InMemoryHostBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryHostBridge {
    pub fn new() -> Self {
        Self {
            tree: None,
            revision: Revision::initial(),
            actions: BTreeMap::new(),
            approval_required_actions: BTreeSet::new(),
            dispatched: Vec::new(),
            islands: BTreeMap::new(),
            active_leases: BTreeMap::new(),
            next_approval_id: 1,
            pending_approvals: 0,
        }
    }

    pub fn with_tree(mut self, tree: SemanticTree) -> Self {
        self.tree = Some(tree);
        self
    }

    pub fn set_tree(&mut self, tree: SemanticTree) {
        self.tree = Some(tree);
    }

    pub fn with_action(mut self, descriptor: ActionDescriptor) -> Self {
        self.actions.insert(descriptor.name.clone(), descriptor);
        self
    }

    pub fn register_action(&mut self, descriptor: ActionDescriptor) {
        self.actions.insert(descriptor.name.clone(), descriptor);
    }

    pub fn mark_action_requires_approval(&mut self, action: impl Into<String>) {
        self.approval_required_actions.insert(action.into());
    }

    pub fn set_lease(&mut self, target: SemanticKey, holder: Actor) {
        self.active_leases.insert(target, holder);
    }

    pub fn revision(&self) -> Revision {
        self.revision
    }

    pub fn dispatched_requests(&self) -> &[ActionRequest] {
        &self.dispatched
    }

    pub fn declared_islands(&self) -> &BTreeMap<SemanticKey, NativeIslandData> {
        &self.islands
    }
}

impl PluginHostBridge for InMemoryHostBridge {
    fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError> {
        let Some(tree) = &self.tree else {
            return Err(HostBridgeError::Unavailable(
                "semantic tree not initialized".to_string(),
            ));
        };
        let root_node = tree
            .get(tree.root_id())
            .ok_or_else(|| HostBridgeError::Internal("missing semantic tree root".to_string()))?;
        Ok(SemanticSummary {
            revision: self.revision,
            total_nodes: tree.len(),
            pending_approvals: self.pending_approvals,
            root: build_summary_node(tree, root_node.id),
        })
    }

    fn query_node(&self, key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError> {
        let Some(tree) = &self.tree else {
            return Err(HostBridgeError::Unavailable(
                "semantic tree not initialized".to_string(),
            ));
        };
        Ok(tree.get_by_key(key).cloned())
    }

    fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError> {
        let Some(tree) = &self.tree else {
            return Err(HostBridgeError::Unavailable(
                "semantic tree not initialized".to_string(),
            ));
        };
        let start_node = match &query.root_key {
            Some(key) => tree
                .get_by_key(key)
                .ok_or_else(|| HostBridgeError::NotFound(format!("semantic key `{key}`")))?,
            None => tree
                .get(tree.root_id())
                .ok_or_else(|| HostBridgeError::Internal("missing root".to_string()))?,
        };
        let mut collected = Vec::new();
        collect_subtree(tree, start_node.id, &mut collected);
        if let Some(roles) = &query.roles {
            collected.retain(|node| roles.contains(&node.role));
        }
        let total_matched = collected.len();
        let offset = query.offset.min(total_matched);
        let end = query
            .limit
            .map(|limit| offset.saturating_add(limit).min(total_matched))
            .unwrap_or(total_matched);
        let next_offset = (end < total_matched).then_some(end);
        Ok(SemanticSubtree {
            revision: self.revision,
            root_key: start_node.key.clone(),
            total_matched,
            offset,
            next_offset,
            nodes: collected[offset..end].to_vec(),
        })
    }

    fn describe_action(&self, action: &str) -> Option<ActionDescriptor> {
        self.actions.get(action).cloned()
    }

    fn dispatch_action(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        let Some(descriptor) = self.actions.get(&request.action).cloned() else {
            return Err(ActionError::UnknownAction {
                action: request.action,
            });
        };
        if let Some(expected) = request.expected_revision
            && expected != self.revision
        {
            return Err(ActionError::RevisionConflict {
                expected,
                current: self.revision,
            });
        }
        if let Some(target) = &request.target {
            for (lease_key, holder) in &self.active_leases {
                if holder != &request.actor
                    && (lease_key.matches_prefix(target) || target.matches_prefix(lease_key))
                {
                    return Err(ActionError::LeaseConflict {
                        target: target.clone(),
                        held_by: holder.clone(),
                        expires_at: LogicalTick::new(100),
                    });
                }
            }
        }
        if self.approval_required_actions.contains(&request.action) {
            let approval_id = ApprovalId::new(self.next_approval_id);
            self.next_approval_id += 1;
            self.pending_approvals += 1;
            let impact_summary = format!("approve `{}` by `{}`", request.action, request.actor.id);
            return Ok(DispatchOutcome::PendingApproval(Box::new(ApprovalRecord {
                id: approval_id,
                request,
                risk: descriptor.risk,
                impact_summary,
                requested_at_revision: self.revision,
                created_at: LogicalTick::new(0),
                expires_at: None,
                status: ApprovalStatus::Pending,
                decided_by: None,
                decision_reason: None,
                decided_at: None,
                execution_revision: None,
            })));
        }

        self.revision = self.revision.next();
        let output = json!({
            "action": request.action,
            "actor": request.actor.id,
            "revision": self.revision.value(),
        });
        self.dispatched.push(request);
        Ok(DispatchOutcome::Applied(ActionOutcome {
            revision: self.revision,
            output,
        }))
    }

    fn declare_native_island(
        &mut self,
        _plugin_id: &str,
        key: &SemanticKey,
        island: NativeIslandData,
    ) -> Result<(), HostBridgeError> {
        self.islands.insert(key.clone(), island);
        Ok(())
    }

    fn revoke_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
    ) -> Result<(), HostBridgeError> {
        if let Some(existing) = self.islands.get(key)
            && existing.provider_plugin_id.as_deref() == Some(plugin_id)
        {
            self.islands.remove(key);
        }
        Ok(())
    }
}

fn build_summary_node(tree: &SemanticTree, id: NodeId) -> SummaryNode {
    let node = tree.get(id).expect("valid tree node id");
    let children = node
        .children
        .iter()
        .map(|&child_id| build_summary_node(tree, child_id))
        .collect();
    SummaryNode {
        key: node.key.clone(),
        role: node.role,
        label: node.label.clone(),
        value: node.value.clone(),
        focused: node.state.focused,
        total_children: node.children.len(),
        collapsed: false,
        pagination: None,
        actions: node.actions.iter().map(|a| a.action.clone()).collect(),
        children,
    }
}

fn collect_subtree(tree: &SemanticTree, id: NodeId, out: &mut Vec<SemanticNode>) {
    if let Some(node) = tree.get(id) {
        out.push(node.clone());
        for &child_id in &node.children {
            collect_subtree(tree, child_id, out);
        }
    }
}
