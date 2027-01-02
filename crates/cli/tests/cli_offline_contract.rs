use std::fs;
use std::process::Command;

use ironside_protocol::cli::{EXIT_OK, EXIT_USAGE_OR_CONTRACT, cli_envelope_schema};
use ironside_protocol::schema::{validate_instance, validate_meta_schema};
use serde_json::Value;

fn is_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_is"))
}

#[test]
fn offline_commands_satisfy_clig_and_json_envelope_contracts() {
    let envelope_schema = cli_envelope_schema();
    validate_meta_schema(&envelope_schema).expect("CLI envelope schema is valid Draft 2020-12");

    let tmp_dir = std::env::temp_dir().join(format!("ironside-cli-test-{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp_dir);

    // 1. --help succeeds with exit 0
    let help = is_bin().arg("--help").output().expect("run is --help");
    assert_eq!(help.status.code(), Some(i32::from(EXIT_OK)));
    let help_stdout = String::from_utf8(help.stdout).unwrap();
    assert!(help_stdout.contains("doctor"));
    assert!(help_stdout.contains("schema"));
    assert!(help_stdout.contains("trace"));

    // 2. doctor --json works offline with empty discovery dir
    let doc = is_bin()
        .args(["--json", "--discovery-dir"])
        .arg(&tmp_dir)
        .arg("doctor")
        .env("NO_COLOR", "1")
        .output()
        .expect("run is doctor");
    assert_eq!(doc.status.code(), Some(i32::from(EXIT_OK)));
    assert!(doc.stderr.is_empty());
    let doc_env: Value = serde_json::from_slice(&doc.stdout).unwrap();
    validate_instance(&envelope_schema, &doc_env).expect("doctor matches CliJsonEnvelope");
    assert_eq!(doc_env["data"]["binary"].as_str(), Some("is"));
    assert_eq!(
        doc_env["data"]["mcp_protocol_version"].as_str(),
        Some("2026-07-28")
    );
    assert_eq!(doc_env["data"]["no_color"].as_bool(), Some(true));
    assert_eq!(doc_env["data"]["offline_ready"].as_bool(), Some(true));

    // 3. schema list + export to file + validate valid & invalid JSON
    let list = is_bin()
        .args(["--json", "schema", "list"])
        .output()
        .expect("run schema list");
    assert_eq!(list.status.code(), Some(i32::from(EXIT_OK)));
    let list_env: Value = serde_json::from_slice(&list.stdout).unwrap();
    validate_instance(&envelope_schema, &list_env).unwrap();
    assert!(list_env["data"]["count"].as_u64().unwrap() >= 18);

    let schema_out = tmp_dir.join("semantic_summary.schema.json");
    let exp = is_bin()
        .args(["--json", "schema", "export", "SemanticSummary", "--out"])
        .arg(&schema_out)
        .output()
        .expect("run schema export");
    assert_eq!(exp.status.code(), Some(i32::from(EXIT_OK)));
    assert!(schema_out.exists());

    let bad_instance = tmp_dir.join("bad_summary.json");
    fs::write(&bad_instance, r#"{"unexpected": true}"#).unwrap();
    let val_bad = is_bin()
        .args(["--json", "schema", "validate", "SemanticSummary"])
        .arg(&bad_instance)
        .output()
        .expect("run schema validate bad");
    assert_eq!(
        val_bad.status.code(),
        Some(i32::from(EXIT_USAGE_OR_CONTRACT))
    );
    let val_bad_stderr = String::from_utf8(val_bad.stderr).unwrap();
    assert!(val_bad_stderr.contains("hint:"));
    let val_bad_env: Value = serde_json::from_slice(&val_bad.stdout).unwrap();
    validate_instance(&envelope_schema, &val_bad_env).unwrap();
    assert_eq!(val_bad_env["ok"].as_bool(), Some(false));

    // 4. trace summary + export Perfetto JSON
    let trace_file = tmp_dir.join("sample.ironside-trace");
    fs::write(
        &trace_file,
        "{\"seq\":1,\"timestamp_us\":10,\"layer\":\"kernel\",\"kind\":\"dispatch\",\"target\":\"todo.add\",\"detail\":\"applied\",\"duration_us\":42}\n",
    )
    .unwrap();
    let trace_sum = is_bin()
        .args(["--json", "trace", "summary"])
        .arg(&trace_file)
        .output()
        .expect("run trace summary");
    assert_eq!(trace_sum.status.code(), Some(i32::from(EXIT_OK)));
    let trace_env: Value = serde_json::from_slice(&trace_sum.stdout).unwrap();
    validate_instance(&envelope_schema, &trace_env).unwrap();
    assert_eq!(trace_env["data"]["event_count"].as_u64(), Some(1));

    let perfetto_out = tmp_dir.join("sample.perfetto.json");
    let trace_exp = is_bin()
        .args(["--json", "trace", "export"])
        .arg(&trace_file)
        .arg("--out")
        .arg(&perfetto_out)
        .output()
        .expect("run trace export");
    assert_eq!(trace_exp.status.code(), Some(i32::from(EXIT_OK)));
    assert!(perfetto_out.exists());

    // 5. completions zsh
    let comp = is_bin()
        .args(["completions", "zsh"])
        .output()
        .expect("run completions");
    assert_eq!(comp.status.code(), Some(i32::from(EXIT_OK)));
    assert!(
        String::from_utf8(comp.stdout)
            .unwrap()
            .contains("#compdef is")
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}
