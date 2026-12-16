use std::collections::BTreeMap;

use ironside_core::agent::{ActionError, Actor, EditLease, LogicalTick};
use ironside_core::semantic::SemanticKey;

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

    pub fn release(&mut self, target: &SemanticKey, holder: &Actor) -> bool {
        match self.leases.get(target) {
            Some(lease) if &lease.holder == holder => {
                self.leases.remove(target);
                true
            }
            _ => false,
        }
    }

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

    pub fn active_leases(&self, now: LogicalTick) -> Vec<&EditLease> {
        self.leases
            .values()
            .filter(|lease| lease.is_active_at(now))
            .collect()
    }

    pub fn clear(&mut self) {
        self.leases.clear();
    }
}
