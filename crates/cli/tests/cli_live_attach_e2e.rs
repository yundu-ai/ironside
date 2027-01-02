#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_devtools::discovery::{DiscoveryEntry, DiscoveryRegistry};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::cli::{EXIT_OK, EXIT_USAGE_OR_CONTRACT, cli_envelope_schema};
use ironside_protocol::jsonrpc::JsonRpcRequest;
use ironside_protocol::mcp::McpServerAdapter;
use ironside_protocol::schema::validate_instance;
use serde_json::{Value, json};

struct MiniCounterApp {
    count: i64,
}

impl KernelApp for MiniCounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("demo.counter", "Demo Counter", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "counter.inc",
                "Increment",
                "Increment the counter by delta",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "delta": { "type": "integer", "minimum": 1 } },
                    "required": ["delta"],
                    "additionalProperties": false
                }),
            )
            .with_output_schema(json!({
                "type": "object",
                "properties": { "count": { "type": "integer" } },
                "required": ["count"]
            })),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "counter.inc" => {
                let delta = request.params["delta"].as_i64().unwrap_or(1);
                self.count += delta;
                Ok(json!({ "count": self.count }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let root = SemanticKey::new("app/root")?;
        let mut b = SemanticTreeBuilder::new();
        b.set_root(
            SemanticNodeDraft::new(root, SemanticRole::Region)
                .with_label(format!("Counter = {}", self.count)),
        )?;
        b.build()
    }
}

fn is_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_is"))
}

#[test]
fn live_attach_commands_and_rpc_work_against_real_local_mcp_endpoint() {
    let envelope_schema = cli_envelope_schema();
    let tmp = std::env::temp_dir().join(format!("ironside-cli-live-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let sock_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target");
    let _ = fs::create_dir_all(&sock_dir);
    let sock_path = sock_dir.join(format!("live-{}.sock", std::process::id()));
    let _ = fs::remove_file(&sock_path);

    let policy = CapabilityPolicy::default_deny().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("*"),
    );
    let cfg = KernelConfig::default().with_policy(policy);
    let kernel = AgentKernel::mount_with_config(MiniCounterApp { count: 0 }, cfg).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let listener = UnixListener::bind(&sock_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let bg = std::thread::spawn(move || {
        let mut adapter = McpServerAdapter::new(handle, Actor::agent("live-cli"));
        while !stop_bg.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let mut line = String::new();
                    let mut reader = BufReader::new(&stream);
                    if reader.read_line(&mut line).is_ok()
                        && !line.trim().is_empty()
                        && let Ok(req) = serde_json::from_str::<JsonRpcRequest>(line.trim())
                        && let Some(resp) = adapter.handle_request(req)
                    {
                        let encoded = serde_json::to_string(&resp).unwrap();
                        let _ = writeln!(stream, "{encoded}");
                        let _ = stream.flush();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    let reg = DiscoveryRegistry::new(tmp.clone());
    let entry = DiscoveryEntry::new(
        std::process::id(),
        "Demo Counter",
        sock_path.display().to_string(),
    );
    reg.register(&entry).unwrap();

    // 1. apps list & resolve
    let list = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args(["apps", "list"])
        .output()
        .unwrap();
    assert_eq!(list.status.code(), Some(i32::from(EXIT_OK)));
    let list_env: Value = serde_json::from_slice(&list.stdout).unwrap();
    validate_instance(&envelope_schema, &list_env).unwrap();
    assert_eq!(list_env["data"]["count"].as_u64(), Some(1));

    let resolve = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args(["apps", "resolve", "Counter"])
        .output()
        .unwrap();
    assert_eq!(resolve.status.code(), Some(i32::from(EXIT_OK)));
    let res_env: Value = serde_json::from_slice(&resolve.stdout).unwrap();
    assert_eq!(
        res_env["data"]["endpoint"].as_str(),
        Some(sock_path.to_str().unwrap())
    );

    // 2. observe & actions
    let obs = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .arg("observe")
        .output()
        .unwrap();
    assert_eq!(
        obs.status.code(),
        Some(i32::from(EXIT_OK)),
        "stderr={}",
        String::from_utf8_lossy(&obs.stderr)
    );
    let obs_env: Value = serde_json::from_slice(&obs.stdout).unwrap();
    validate_instance(&envelope_schema, &obs_env).unwrap();

    let acts = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .arg("actions")
        .output()
        .unwrap();
    assert_eq!(acts.status.code(), Some(i32::from(EXIT_OK)));
    let acts_env: Value = serde_json::from_slice(&acts.stdout).unwrap();
    assert_eq!(acts_env["data"]["count"].as_u64(), Some(1));

    // 3. invoke --dry-run (valid + invalid)
    let dry_bad = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args([
            "invoke",
            "counter.inc",
            "--params",
            r#"{"delta":0}"#,
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert_eq!(
        dry_bad.status.code(),
        Some(i32::from(EXIT_USAGE_OR_CONTRACT))
    );

    let dry_ok = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args([
            "invoke",
            "counter.inc",
            "--params",
            r#"{"delta":3}"#,
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert_eq!(dry_ok.status.code(), Some(i32::from(EXIT_OK)));
    let dry_env: Value = serde_json::from_slice(&dry_ok.stdout).unwrap();
    assert_eq!(dry_env["data"]["dry_run"].as_bool(), Some(true));

    // 4. real invoke & rpc escape hatch
    let inv = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args(["invoke", "counter.inc", "--params", r#"{"delta":5}"#])
        .output()
        .unwrap();
    assert_eq!(inv.status.code(), Some(i32::from(EXIT_OK)));
    let inv_env: Value = serde_json::from_slice(&inv.stdout).unwrap();
    assert_eq!(
        inv_env["data"]["outcome"]["output"]["count"].as_i64(),
        Some(5)
    );

    let rpc = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp)
        .args(["rpc", "server/discover"])
        .output()
        .unwrap();
    assert_eq!(rpc.status.code(), Some(i32::from(EXIT_OK)));
    let rpc_env: Value = serde_json::from_slice(&rpc.stdout).unwrap();
    assert_eq!(
        rpc_env["data"]["result"]["resultType"].as_str(),
        Some("complete")
    );

    stop.store(true, Ordering::SeqCst);
    let _ = bg.join();
    let _ = fs::remove_file(&sock_path);
    let _ = fs::remove_dir_all(&tmp);
}
