use ironside_core::agent::{CapabilityPolicy, HeadlessApprovalPolicy, LeaseConflictPolicy};

/// `AgentKernel` 运行期治理配置（策略、租约冲突处理、审批超时与人类附着状态）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelConfig {
    pub policy: CapabilityPolicy,
    pub lease_conflict_policy: LeaseConflictPolicy,
    pub headless_approval_policy: HeadlessApprovalPolicy,
    pub human_attached: bool,
    pub default_approval_ttl_ticks: Option<u64>,
    pub summary_collapse_threshold: usize,
    pub action_log_capacity: usize,
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            policy: CapabilityPolicy::human_and_system_default(),
            lease_conflict_policy: LeaseConflictPolicy::Reject,
            headless_approval_policy: HeadlessApprovalPolicy::default(),
            human_attached: false,
            default_approval_ttl_ticks: Some(300),
            summary_collapse_threshold: 5,
            action_log_capacity: 256,
        }
    }
}

impl KernelConfig {
    pub fn with_policy(mut self, policy: CapabilityPolicy) -> Self {
        self.policy = policy;
        self
    }

    pub fn with_lease_conflict_policy(mut self, policy: LeaseConflictPolicy) -> Self {
        self.lease_conflict_policy = policy;
        self
    }

    pub fn with_headless_approval_policy(mut self, policy: HeadlessApprovalPolicy) -> Self {
        self.headless_approval_policy = policy;
        self
    }

    pub fn with_human_attached(mut self, attached: bool) -> Self {
        self.human_attached = attached;
        self
    }

    pub fn with_default_approval_ttl(mut self, ttl_ticks: Option<u64>) -> Self {
        self.default_approval_ttl_ticks = ttl_ticks;
        self
    }

    pub fn with_summary_collapse_threshold(mut self, threshold: usize) -> Self {
        self.summary_collapse_threshold = threshold.max(1);
        self
    }

    pub fn with_action_log_capacity(mut self, capacity: usize) -> Self {
        self.action_log_capacity = capacity.max(1);
        self
    }
}
