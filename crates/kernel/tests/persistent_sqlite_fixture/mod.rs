#![cfg(feature = "sqlite-store")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalId, CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, SnapshotableKernelApp,
    SqliteKernelStore, SqliteStoreConfig,
};
use serde_json::{Value, json};

static NEXT_DIR_ID: AtomicU64 = AtomicU64::new(1);

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let id = NEXT_DIR_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ironside-persist-{name}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct LedgerApp {
    app_id: String,
    items: Vec<(u64, String)>,
    next_id: u64,
}

impl LedgerApp {
    pub fn new() -> Self {
        Self::with_id("ledger.persist")
    }

    pub fn with_id(app_id: &str) -> Self {
        Self {
            app_id: app_id.to_string(),
            items: vec![(1, "Seed".to_string())],
            next_id: 2,
        }
    }
}

impl KernelApp for LedgerApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(&self.app_id, "Ledger", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "ledger.add",
                "Add",
                "Add item",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["title"] }),
            ),
            ActionDescriptor::new(
                "ledger.remove",
                "Remove",
                "Remove item",
                ActionRisk::Destructive,
                json!({ "type": "object", "required": ["id"] }),
            ),
        ]
    }

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
        match req.action.as_str() {
            "ledger.add" => {
                let title = req
                    .params
                    .get("title")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing title".into(),
                    })?;
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, title.to_string()));
                Ok(json!({ "id": id, "title": title }))
            }
            "ledger.remove" => {
                let id = req
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let before = self.items.len();
                self.items.retain(|(item_id, _)| *item_id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("item {id} not found"),
                    });
                }
                Ok(json!({ "removed": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("ledger")?, SemanticRole::Document)
                .with_label("Ledger"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("ledger/list")?, SemanticRole::List)
                .with_label("Entries"),
        )?;
        for (id, title) in &self.items {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("ledger/item/{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

impl SnapshotableKernelApp for LedgerApp {
    fn capture_state_snapshot(&self) -> Result<Value, String> {
        Ok(json!({ "items": self.items, "next_id": self.next_id }))
    }

    fn restore_state_snapshot(&mut self, state: &Value) -> Result<(), String> {
        let raw_items = state.get("items").cloned().ok_or("missing items")?;
        self.items = serde_json::from_value(raw_items).map_err(|e| e.to_string())?;
        self.next_id = state
            .get("next_id")
            .and_then(Value::as_u64)
            .ok_or("missing next_id")?;
        Ok(())
    }
}

pub fn ledger_config() -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("ledger.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("ledger.*")
                .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

pub fn open_ledger(path: &Path) -> AgentKernel<LedgerApp, SqliteKernelStore> {
    let store = SqliteKernelStore::open(path, SqliteStoreConfig::default()).unwrap();
    AgentKernel::open_with_store(LedgerApp::new(), ledger_config(), store).unwrap()
}

pub fn open_expect_err(path: &Path, app_id: &str) -> ironside_kernel::KernelMountError {
    let store = SqliteKernelStore::open(path, SqliteStoreConfig::default()).unwrap();
    AgentKernel::open_with_store(LedgerApp::with_id(app_id), ledger_config(), store)
        .err()
        .expect("expected open_with_store to fail")
}

pub fn add_item(kernel: &mut AgentKernel<LedgerApp, SqliteKernelStore>, title: &str) {
    kernel
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "ledger.add",
            json!({ "title": title }),
        ))
        .unwrap();
}

pub fn request_pending_remove(
    kernel: &mut AgentKernel<LedgerApp, SqliteKernelStore>,
    id: u64,
) -> ApprovalId {
    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(ActionRequest::new(
            Actor::agent("bot"),
            "ledger.remove",
            json!({ "id": id }),
        ))
        .unwrap()
    else {
        panic!("expected pending approval");
    };
    pending.id
}

pub fn seed_valid_db(tmp: &TempDir, name: &str) -> PathBuf {
    let p = tmp.path(name);
    {
        let mut k = open_ledger(&p);
        for idx in 1..=4u64 {
            add_item(&mut k, &format!("Seed-{idx}"));
        }
    }
    let mut store = SqliteKernelStore::open(&p, SqliteStoreConfig::default()).unwrap();
    store.checkpoint_wal().unwrap();
    p
}
