use super::runner::resolve_cargo_term_color;
use super::{GateCommand, GateTarget, TargetSummary, format_summary_json, parse_gate_args};

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|v| (*v).to_string()).collect()
}

#[test]
fn parses_colon_and_subcommand_forms_equivalently() {
    let a = parse_gate_args("gate:crates", &[]).expect("gate:crates");
    let b = parse_gate_args("gate", &s(&["crates"])).expect("gate crates");
    assert_eq!(a, b);
    let GateCommand::Run(opts) = a else {
        panic!("expected Run");
    };
    assert_eq!(opts.targets, vec![GateTarget::Crates]);
    assert!(!opts.dry_run);
    assert!(!opts.json);
}

#[test]
fn parses_web_docs_native_android_and_all_targets() {
    let GateCommand::Run(web) = parse_gate_args("gate:web", &s(&["--dry-run", "--json"])).unwrap()
    else {
        panic!("expected Run");
    };
    assert_eq!(web.targets, vec![GateTarget::Web]);
    assert!(web.dry_run);
    assert!(web.json);

    let GateCommand::Run(all) =
        parse_gate_args("gate:all", &s(&["--skip-android"])).expect("gate:all")
    else {
        panic!("expected Run");
    };
    assert_eq!(
        all.targets,
        vec![
            GateTarget::Docs,
            GateTarget::Crates,
            GateTarget::Native,
            GateTarget::Web,
        ]
    );
}

#[test]
fn default_gate_matches_ci_yml_and_deduplicates_targets() {
    let GateCommand::Run(default_opts) = parse_gate_args("gate", &[]).unwrap() else {
        panic!("expected Run");
    };
    assert_eq!(
        default_opts.targets,
        vec![
            GateTarget::Docs,
            GateTarget::Crates,
            GateTarget::Native,
            GateTarget::Android,
        ]
    );

    let GateCommand::Run(dedup) =
        parse_gate_args("gate", &s(&["crates", "web", "check", "web"])).unwrap()
    else {
        panic!("expected Run");
    };
    assert_eq!(dedup.targets, vec![GateTarget::Crates, GateTarget::Web]);
}

#[test]
fn rejects_unknown_targets_and_empty_colon_suffix() {
    assert!(parse_gate_args("gate:", &[]).is_err());
    assert!(parse_gate_args("gate:unknown", &[]).is_err());
    assert!(parse_gate_args("gate", &s(&["nonexistent"])).is_err());
    assert_eq!(
        parse_gate_args("gate", &s(&["--help"])).unwrap(),
        GateCommand::Help
    );
}

#[test]
fn color_resolution_respects_explicit_env_no_color_and_tty() {
    assert_eq!(resolve_cargo_term_color(Some("auto"), true, false), "auto");
    assert_eq!(resolve_cargo_term_color(None, true, true), "never");
    assert_eq!(resolve_cargo_term_color(None, false, false), "never");
    assert_eq!(resolve_cargo_term_color(None, false, true), "always");
}

#[test]
fn summary_json_formats_success_and_escaped_failure_with_rerun() {
    let ok_json = format_summary_json(
        true,
        false,
        420,
        &[TargetSummary {
            target: GateTarget::Docs,
            ok: true,
            duration_ms: 418,
            steps: 1,
            error: None,
        }],
        None,
        None,
    );
    assert!(ok_json.contains("\"ok\":true"));
    assert!(ok_json.contains("\"target\":\"docs\""));
    assert!(ok_json.contains("\"rerun\":null"));

    let fail_json = format_summary_json(
        false,
        false,
        99,
        &[TargetSummary {
            target: GateTarget::Crates,
            ok: false,
            duration_ms: 98,
            steps: 2,
            error: Some("bad \"quote\"\nline2".to_string()),
        }],
        Some(GateTarget::Crates),
        Some("bad \"quote\"\nline2"),
    );
    assert!(fail_json.contains("\"ok\":false"));
    assert!(fail_json.contains("\"failed_target\":\"crates\""));
    assert!(fail_json.contains("\"rerun\":\"cargo gate:crates\""));
    assert!(fail_json.contains("bad \\\"quote\\\"\\nline2"));
}
