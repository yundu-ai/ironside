use std::collections::BTreeMap;

use ironside_core::agent::{
    ActionError, ActionRequest, ActionRisk, Actor, ApprovalId, ApprovalRecord, ApprovalStatus,
    LogicalTick, Revision,
};

#[derive(Debug, Default)]
pub struct ApprovalManager {
    next_id: u64,
    records: BTreeMap<ApprovalId, ApprovalRecord>,
}

impl ApprovalManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            records: BTreeMap::new(),
        }
    }

    pub fn create(
        &mut self,
        request: ActionRequest,
        risk: ActionRisk,
        impact_summary: String,
        requested_at_revision: Revision,
        now: LogicalTick,
        expires_at: Option<LogicalTick>,
    ) -> ApprovalRecord {
        let id = ApprovalId::new(self.next_id);
        self.next_id += 1;
        let record = ApprovalRecord {
            id,
            request,
            risk,
            impact_summary,
            requested_at_revision,
            created_at: now,
            expires_at,
            status: ApprovalStatus::Pending,
            decided_by: None,
            decision_reason: None,
            decided_at: None,
            execution_revision: None,
        };
        self.records.insert(id, record.clone());
        record
    }

    pub fn rollback_pending(&mut self, id: ApprovalId) {
        self.records.remove(&id);
        if id.value().saturating_add(1) == self.next_id {
            self.next_id = id.value().max(1);
        }
    }

    pub fn insert_restored(&mut self, record: ApprovalRecord) {
        self.next_id = self.next_id.max(record.id.value().saturating_add(1));
        self.records.insert(record.id, record);
    }

    pub fn ensure_next_id_above(&mut self, id: ApprovalId) {
        self.next_id = self.next_id.max(id.value().saturating_add(1));
    }

    pub fn get(&self, id: ApprovalId) -> Option<&ApprovalRecord> {
        self.records.get(&id)
    }

    pub fn all(&self) -> Vec<&ApprovalRecord> {
        self.records.values().collect()
    }

    pub fn pending(&self) -> Vec<&ApprovalRecord> {
        self.records
            .values()
            .filter(|record| record.status == ApprovalStatus::Pending)
            .collect()
    }

    pub fn expire_due(&mut self, now: LogicalTick) -> Vec<ApprovalId> {
        let mut expired = Vec::new();
        for record in self.records.values_mut() {
            if record.status == ApprovalStatus::Pending
                && let Some(deadline) = record.expires_at
                && now >= deadline
            {
                record.status = ApprovalStatus::Expired;
                record.decided_at = Some(now);
                record.decision_reason = Some("expired by logical clock timeout".to_string());
                expired.push(record.id);
            }
        }
        expired
    }

    pub fn get_pending_mut(&mut self, id: ApprovalId) -> Result<&mut ApprovalRecord, ActionError> {
        let record = self
            .records
            .get_mut(&id)
            .ok_or(ActionError::ApprovalNotFound { id })?;
        if record.status != ApprovalStatus::Pending {
            return Err(ActionError::ApprovalNotPending {
                id,
                status: record.status,
            });
        }
        Ok(record)
    }

    pub fn finalize(
        &mut self,
        id: ApprovalId,
        status: ApprovalStatus,
        decided_by: Actor,
        reason: Option<String>,
        now: LogicalTick,
        execution_revision: Option<Revision>,
    ) -> Result<ApprovalRecord, ActionError> {
        let record = self.get_pending_mut(id)?;
        record.status = status;
        record.decided_by = Some(decided_by);
        record.decision_reason = reason;
        record.decided_at = Some(now);
        record.execution_revision = execution_revision;
        Ok(record.clone())
    }
}
