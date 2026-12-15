use std::collections::BTreeMap;

use ironside_core::agent::{ActionError, Actor, EditLease, LogicalTick};
use ironside_core::semantic::SemanticKey;

/// 管理所有活动 `EditLease` 的确定性逻辑时钟租约表。
#[derive(Debug, Default)]
pub struct LeaseManager {
    leases: BTreeMap<SemanticKey, EditLease>,
}

impl LeaseManager {
    pub fn new() -> Self {
        Self {
            leases: BTreeMap::new(),
        }
    }

    /// 为指定 `SemanticKey` 申请或续约软性 `EditLease`；若其他主体已持有未过期冲突租约则拒绝。
    pub fn acquire_or_renew(
        &mut self,
        target: SemanticKey,
        holder: Actor,
        now: LogicalTick,
        ttl_ticks: u64,
    ) -> Result<EditLease, ActionError> {
        self.purge_expired(now);
        if let Some(existing) = self.find_conflict(&holder, &target, now) {
            return Err(ActionError::LeaseConflict {
                target: existing.target.clone(),
                held_by: existing.holder.clone(),
                expires_at: existing.expires_at,
            });
        }

        let lease = EditLease {
            target: target.clone(),
            holder,
            acquired_at: now,
            expires_at: now.saturating_add(ttl_ticks.max(1)),
        };
        self.leases.insert(target, lease.clone());
        Ok(lease)
    }

    /// 由持有者显式释放指定节点的 `EditLease`。
    pub fn release(&mut self, target: &SemanticKey, holder: &Actor) -> bool {
        match self.leases.get(target) {
            Some(lease) if &lease.holder == holder => {
                self.leases.remove(target);
                true
            }
            _ => false,
        }
    }

    /// 清理所有逻辑时刻小于等于 `now` 的已过期租约，返回被清理的节点键列表。
    pub fn purge_expired(&mut self, now: LogicalTick) -> Vec<SemanticKey> {
        let expired: Vec<SemanticKey> = self
            .leases
            .iter()
            .filter_map(|(key, lease)| (!lease.is_active_at(now)).then_some(key.clone()))
            .collect();
        for key in &expired {
            self.leases.remove(key);
        }
        expired
    }

    /// 查找与 `(actor, target)` 存在同节点/祖先/后代重叠的活动租约。
    pub fn find_conflict(
        &self,
        actor: &Actor,
        target: &SemanticKey,
        now: LogicalTick,
    ) -> Option<&EditLease> {
        self.leases
            .values()
            .find(|lease| lease.is_active_at(now) && lease.conflicts_with(actor, target))
    }

    /// 返回当前全部活动租约快照。
    pub fn active_leases(&self, now: LogicalTick) -> Vec<&EditLease> {
        self.leases
            .values()
            .filter(|lease| lease.is_active_at(now))
            .collect()
    }
}
