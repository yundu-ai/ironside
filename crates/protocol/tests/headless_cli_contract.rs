use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle, parse_action_log_ndjson,
    replay_action_log_ndjson,
};
use ironside_protocol::cli::{
    CliReplaySummary, EXIT_APPROVAL_PENDING, EXIT_CONFLICT, EXIT_OK, EXIT_PERMISSION_DENIED,
    EXIT_USAGE_OR_CONTRACT, cli_envelope_schema, execute_cli,
};
use ironside_protocol::schema::{validate_instance, validate_meta_schema};
use serde_json::{Value, json};

struct MiniMemoApp {
    memos: Vec<String>,
}

impl MiniMemoApp {
    fn new() -> Self {
        Self {
            memos: vec!["Initial Memo".into()],
        }
    }
}

impl KernelApp for MiniMemoApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("memo.cli", "Memo CLI", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "memo.add",
                "Add Memo",
                "Append a new memo entry",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "text": { "type": "string", "minLength": 1 } },
                    "required": ["text"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "memo.clear",
                "Clear All",
                "Delete all memos",
                ActionRisk::Destructive,
                json!({ "type": "object", "additionalProperties": false }),
            ),
            ActionDescriptor::new(
                "secret.export",
                "Export Secrets",
                "Unauthorized external action",
                ActionRisk::External,
                json!({ "type": "object", "additionalProperties": false }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "memo.add" => {
                let text = request.params["text"].as_str().unwrap().to_string();
                self.memos.push(text.clone());
                Ok(json!({ "count": self.memos.len(), "added": text }))
            }
            "memo.clear" => {
                let removed = self.memos.len();
                self.memos.clear();
                Ok(json!({ "removed": removed }))
            }
            "secret.export" => Ok(json!({ "exported": true })),
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("memo")?, SemanticRole::Document)
                .with_label("Memos"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("memo/list")?, SemanticRole::List),
        )?;
        for (idx, text) in self.memos.iter().enumerate() {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("memo/list/item:{idx}"))?,
                    SemanticRole::ListItem,
                )
                .with_value(text.clone()),
            )?;
        }
        b.build()
    }
}

fn memo_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("memo.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("memo.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

fn run_cli_cmd(handle: &KernelHandle, argv: &[&str]) -> (u8, String, String) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let replay_fn = |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(MiniMemoApp::new(), memo_config(), ndjson)?;
        Ok(CliReplaySummary {
            revision: replayed.revision(),
            total_nodes: replayed.semantic_tree().len(),
            replayed_entries: count,
        })
    };
    let code = execute_cli(argv, handle, Some(replay_fn), &mut stdout, &mut stderr);
    (
        code.code(),
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}

#[test]
fn cli_enforces_schema_stdout_stderr_separation_exit_codes_and_ndjson_replay() {
    let envelope_schema = cli_envelope_schema();
    validate_meta_schema(&envelope_schema).expect("CLI envelope passes Draft 2020-12 meta-schema");

    let handle = KernelHandle::local(
        AgentKernel::mount_with_config(MiniMemoApp::new(), memo_config()).unwrap(),
    );

    let (code, out, _) = run_cli_cmd(&handle, &["ironside-headless", "--help"]);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("observe"));

    let (code, out, err) = run_cli_cmd(&handle, &["ironside-headless", "observe"]);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("Summary @ rev:0"));
    assert!(err.contains("completed"));

    let (code, out, err) = run_cli_cmd(&handle, &["ironside-headless", "--json", "observe"]);
    assert_eq!(code, EXIT_OK);
    assert!(err.is_empty());
    let parsed: Value = serde_json::from_str(out.trim()).expect("pure JSON stdout");
    validate_instance(&envelope_schema, &parsed).expect("observe JSON matches schema");
    assert_eq!(parsed["ok"], json!(true));

    let (code, out, err) = run_cli_cmd(
        &handle,
        &[
            "ironside-headless",
            "--json",
            "invoke",
            "memo.add",
            "--params",
            r#"{"text":"","extra":1}"#,
        ],
    );
    assert_eq!(code, EXIT_USAGE_OR_CONTRACT);
    assert!(!err.is_empty());
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("error envelope matches schema");

    let (code, out, _) = run_cli_cmd(
        &handle,
        &["ironside-headless", "--json", "invoke", "secret.export"],
    );
    assert_eq!(code, EXIT_PERMISSION_DENIED);
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("permission error envelope matches schema");

    let (code, out, _) = run_cli_cmd(
        &handle,
        &[
            "ironside-headless",
            "--json",
            "invoke",
            "memo.add",
            "--params",
            r#"{"text":"CLI Item"}"#,
            "--expected-revision",
            "0",
        ],
    );
    assert_eq!(code, EXIT_OK);
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("invoke envelope matches schema");

    let (code, out, _) = run_cli_cmd(
        &handle,
        &[
            "ironside-headless",
            "--json",
            "invoke",
            "memo.add",
            "--params",
            r#"{"text":"Stale"}"#,
            "--expected-revision",
            "0",
        ],
    );
    assert_eq!(code, EXIT_CONFLICT);
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("conflict envelope matches schema");

    let (code, out, _) = run_cli_cmd(
        &handle,
        &["ironside-headless", "--json", "invoke", "memo.clear"],
    );
    assert_eq!(code, EXIT_APPROVAL_PENDING);
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("pending envelope matches schema");
    let approval_id = parsed["data"]["id"].as_u64().unwrap().to_string();

    let (code, out, _) = run_cli_cmd(
        &handle,
        &[
            "ironside-headless",
            "--json",
            "--actor-kind",
            "human",
            "--actor-id",
            "alice",
            "approvals",
            "approve",
            &approval_id,
            "--reason",
            "approved via CLI",
        ],
    );
    assert_eq!(code, EXIT_OK);
    let parsed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &parsed).expect("approve envelope matches schema");

    let (code, out, _) = run_cli_cmd(&handle, &["ironside-headless", "--json", "log", "export"]);
    assert_eq!(code, EXIT_OK);
    let exported: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &exported).expect("export envelope matches schema");
    let ndjson = exported["data"]["ndjson"].as_str().unwrap().to_string();

    let (code, out, _) = run_cli_cmd(
        &handle,
        &[
            "ironside-headless",
            "--json",
            "log",
            "replay",
            "--ndjson",
            &ndjson,
        ],
    );
    assert_eq!(code, EXIT_OK);
    let replayed: Value = serde_json::from_str(out.trim()).unwrap();
    validate_instance(&envelope_schema, &replayed).expect("replay envelope matches schema");
    assert_eq!(replayed["data"]["revision"], json!(2));

    // Doctor command succeeds offline and matches CliJsonEnvelope schema.
    let (doc_code, doc_out, doc_err) =
        run_cli_cmd(&handle, &["ironside-headless", "--json", "doctor"]);
    assert_eq!(doc_code, EXIT_OK);
    assert!(doc_err.is_empty());
    let doc_env: Value = serde_json::from_str(doc_out.trim()).unwrap();
    validate_instance(&envelope_schema, &doc_env).expect("doctor envelope matches schema");
    assert_eq!(doc_env["data"]["status"].as_str(), Some("ok"));
    assert!(doc_env["data"]["core_schema_count"].as_u64().unwrap() >= 15);

    // Errors emit actionable hints to stderr per clig.dev.
    let (bad_code, _bad_out, bad_err) = run_cli_cmd(
        &handle,
        &["ironside-headless", "invoke", "nonexistent.action"],
    );
    assert_eq!(bad_code, EXIT_USAGE_OR_CONTRACT);
    assert!(bad_err.contains("hint:"));
}
