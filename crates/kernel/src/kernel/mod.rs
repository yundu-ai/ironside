mod approval_ops;
mod dispatch;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionOutcome, Actor, ApprovalId,
    ApprovalRecord, CapabilityPolicy, CatchUpResponse, EditLease, LogicalTick, Revision,
    RevisionPatch, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{SemanticKey, SemanticTree, SemanticTreeError};

use crate::app::{KernelApp, KernelAppMetadata};
use crate::approval::ApprovalManager;
use crate::config::KernelConfig;
use crate::lease::LeaseManager;
use crate::observe::{build_summary, query_subtree};
use crate::store::{
    EventStore, InMemoryEventStore, InMemorySnapshotStore, SnapshotStore, export_action_log_ndjson,
};

/// 推进逻辑时钟后自动过期的租约与审批摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClockAdvanceReport {
    pub now: LogicalTick,
    pub expired_leases: Vec<SemanticKey>,
    pub expired_approvals: Vec<ApprovalId>,
}

/// 审批单裁决完成后的结构化回执。
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalResolution {
    pub approval: ApprovalRecord,
    pub outcome: Option<ActionOutcome>,
}

/// 模型无关、零 I/O 的单写者确定性 `AgentKernel` 状态机。
pub struct AgentKernel<
    A: KernelApp,
    E: EventStore = InMemoryEventStore,
    S: SnapshotStore = InMemorySnapshotStore,
> {
    pub(super) app: A,
    metadata: KernelAppMetadata,
    pub(super) config: KernelConfig,
    pub(super) clock: LogicalTick,
    pub(super) revision: Revision,
    pub(super) semantic_tree: SemanticTree,
    pub(super) leases: LeaseManager,
    pub(super) approvals: ApprovalManager,
    pub(super) event_store: E,
    pub(super) snapshot_store: S,
    pub(super) next_log_seq: u64,
    pub(super) last_patch: Option<RevisionPatch>,
}

impl<A: KernelApp> AgentKernel<A, InMemoryEventStore, InMemorySnapshotStore> {
    /// 使用默认安全配置与内存存储挂载 `KernelApp`。
    pub fn mount(app: A) -> Result<Self, SemanticTreeError> {
        Self::mount_with_config(app, KernelConfig::default())
    }

    /// 使用显式治理配置与默认有界内存窗口挂载 `KernelApp`。
    pub fn mount_with_config(app: A, config: KernelConfig) -> Result<Self, SemanticTreeError> {
        let cap = config.action_log_capacity;
        Self::mount_with_stores(
            app,
            config,
            InMemoryEventStore::with_capacity(cap),
            InMemorySnapshotStore::new(),
        )
    }
}

impl<A: KernelApp, E: EventStore, S: SnapshotStore> AgentKernel<A, E, S> {
    /// 使用自定义 `EventStore` 与 `SnapshotStore` 挂载 `KernelApp`。
    pub fn mount_with_stores(
        app: A,
        config: KernelConfig,
        event_store: E,
        mut snapshot_store: S,
    ) -> Result<Self, SemanticTreeError> {
        let metadata = app.metadata();
        let semantic_tree = app.project_semantic_tree()?;
        snapshot_store.save_snapshot(Revision::initial(), semantic_tree.clone());
        Ok(Self {
            app,
            metadata,
            config,
            clock: LogicalTick::new(0),
            revision: Revision::initial(),
            semantic_tree,
            leases: LeaseManager::new(),
            approvals: ApprovalManager::new(),
            event_store,
            snapshot_store,
            next_log_seq: 1,
            last_patch: None,
        })
    }

    pub fn metadata(&self) -> &KernelAppMetadata {
        &self.metadata
    }

    pub fn config(&self) -> &KernelConfig {
        &self.config
    }

    pub fn policy(&self) -> &CapabilityPolicy {
        &self.config.policy
    }

    pub fn set_policy(&mut self, policy: CapabilityPolicy) {
        self.config.policy = policy;
    }

    pub fn set_human_attached(&mut self, attached: bool) {
        self.config.human_attached = attached;
    }

    pub const fn clock(&self) -> LogicalTick {
        self.clock
    }

    pub const fn revision(&self) -> Revision {
        self.revision
    }

    pub fn semantic_tree(&self) -> &SemanticTree {
        &self.semantic_tree
    }

    pub fn last_patch(&self) -> Option<&RevisionPatch> {
        self.last_patch.as_ref()
    }

    pub fn actions(&self) -> Vec<ActionDescriptor> {
        self.app.actions()
    }

    pub fn authorized_actions_for(&self, actor: &Actor) -> Vec<ActionDescriptor> {
        self.app
            .actions()
            .into_iter()
            .filter(|desc| {
                self.config
                    .policy
                    .may_invoke_action(actor, &desc.name, desc.risk)
            })
            .collect()
    }

    pub fn app(&self) -> &A {
        &self.app
    }

    /// 导出当前默认阈值下的低开销 `SemanticTree` 摘要视图。
    pub fn observe_summary(&self) -> SemanticSummary {
        self.observe_summary_with_threshold(self.config.summary_collapse_threshold)
    }

    /// 按显式长集合折叠阈值导出 `SemanticTree` 摘要视图。
    pub fn observe_summary_with_threshold(&self, collapse_threshold: usize) -> SemanticSummary {
        build_summary(
            &self.semantic_tree,
            self.revision,
            self.approvals.pending().len(),
            collapse_threshold,
        )
    }

    /// 按 `SemanticKey` 或角色过滤执行分页局部子树观测。
    pub fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, ActionError> {
        query_subtree(&self.semantic_tree, self.revision, query)
    }

    /// 断线重连后按客户端已知的 `last_revision` 追赶变更。
    pub fn catch_up_since(&self, last_revision: Revision) -> CatchUpResponse {
        if last_revision == self.revision {
            return CatchUpResponse::UpToDate {
                revision: self.revision,
            };
        }
        match self.event_store.patches_since(last_revision, self.revision) {
            Some(patches) => CatchUpResponse::Patches {
                from: last_revision,
                to: self.revision,
                patches,
            },
            None => CatchUpResponse::ResyncRequired {
                current_revision: self.revision,
                summary: self.observe_summary(),
            },
        }
    }

    /// 读取当前窗口内全部 `ActionLog` 审计记录。
    pub fn action_log(&self) -> Vec<ActionLogEntry> {
        self.event_store.entries()
    }

    /// 将当前窗口内 `ActionLog` 导出为标准 NDJSON 文本。
    pub fn export_action_log_ndjson(&self) -> Result<String, String> {
        export_action_log_ndjson(&self.event_store.entries())
    }

    /// 读取快照存储中的最新快照。
    pub fn latest_stored_snapshot(&self) -> Option<(Revision, &SemanticTree)> {
        self.snapshot_store.latest_snapshot()
    }

    /// 推进逻辑时钟并自动清理已到期的 `EditLease` 与 `Pending` 审批单。
    pub fn advance_clock(&mut self, delta_ticks: u64) -> ClockAdvanceReport {
        self.clock = self.clock.saturating_add(delta_ticks);
        let expired_leases = self.leases.purge_expired(self.clock);
        let expired_approvals = self.approvals.expire_due(self.clock);
        ClockAdvanceReport {
            now: self.clock,
            expired_leases,
            expired_approvals,
        }
    }

    pub fn acquire_edit_lease(
        &mut self,
        target: SemanticKey,
        holder: Actor,
        ttl_ticks: u64,
    ) -> Result<EditLease, ActionError> {
        if self.semantic_tree.get_by_key(&target).is_none() {
            return Err(ActionError::TargetNotFound { target });
        }
        self.leases
            .acquire_or_renew(target, holder, self.clock, ttl_ticks)
    }

    pub fn release_edit_lease(&mut self, target: &SemanticKey, holder: &Actor) -> bool {
        self.leases.release(target, holder)
    }

    pub fn active_leases(&self) -> Vec<&EditLease> {
        self.leases.active_leases(self.clock)
    }

    pub fn approval(&self, id: ApprovalId) -> Option<&ApprovalRecord> {
        self.approvals.get(id)
    }

    pub fn approvals(&self) -> Vec<&ApprovalRecord> {
        self.approvals.all()
    }

    pub fn pending_approvals(&self) -> Vec<&ApprovalRecord> {
        self.approvals.pending()
    }
}
