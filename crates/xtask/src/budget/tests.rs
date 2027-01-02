use std::path::PathBuf;

use super::slice::{
    MINIMAL_SLICE_FEATURES, MINIMAL_SLICE_PACKAGE, MINIMAL_SLICE_TARGET, MinimalSliceDepAudit,
    count_unique_crates_from_tree, format_minimal_slice_json,
};
use super::{
    ARM64_STATICLIB_BUDGET_BYTES, ParsedMetrics, evaluate_staticlib_audit, format_budget_json,
    format_metrics_json, format_staticlib_json, parse_budget_args, parse_budget_metrics,
};

#[test]
fn parse_budget_args_defaults_to_release_mode() {
    let opts = parse_budget_args(&[]).expect("default args valid");
    assert!(opts.release_profile);
    assert!(!opts.json_mode);
    assert!(!opts.strict_size);
    assert!(!opts.allow_size_overrun);

    let flags = vec![
        "--json".to_string(),
        "--strict-size".to_string(),
        "--allow-size-overrun".to_string(),
    ];
    let parsed = parse_budget_args(&flags).expect("flags valid");
    assert!(parsed.release_profile);
    assert!(parsed.json_mode);
    assert!(parsed.strict_size);
    assert!(parsed.allow_size_overrun);

    assert!(parse_budget_args(&["--bogus".to_string()]).is_err());
}

#[test]
fn parse_budget_metrics_extracts_sorted_release_measurements() {
    let raw = "\
running 4 tests
IRONSIDE_BUDGET_METRIC id=budget_5_gpu_steady_frame readback_median_ms=2.931 submit_median_us=179
test budget_4_and_5 ... ok
IRONSIDE_BUDGET_METRIC id=budget_1_virtual_list_10k p99_us=1563 max_mounted_nodes=47
";
    let metrics = parse_budget_metrics(raw);
    let keys: Vec<&str> = metrics.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec!["budget_1_virtual_list_10k", "budget_5_gpu_steady_frame"]
    );
    let json = format_metrics_json(&metrics);
    assert!(
        json.contains("\"budget_1_virtual_list_10k\":{\"p99_us\":1563,\"max_mounted_nodes\":47}")
    );
    assert!(json.contains("\"readback_median_ms\":2.931"));
}

#[test]
fn staticlib_audit_enforces_strict_budget_unless_overrun_explicitly_allowed() {
    let not_built = evaluate_staticlib_audit(None, ARM64_STATICLIB_BUDGET_BYTES, false, false);
    assert_eq!(not_built.status, "not_built");
    assert_eq!(not_built.within_budget, None);
    assert!(!not_built.failed_gate());

    let within = evaluate_staticlib_audit(
        Some((PathBuf::from("libironside_ui.a"), 5 * 1024 * 1024)),
        ARM64_STATICLIB_BUDGET_BYTES,
        true,
        false,
    );
    assert_eq!(within.status, "within_budget");
    assert_eq!(within.within_budget, Some(true));
    assert!(!within.failed_gate());

    // Unlinked `.a` archive over budget reports transparently without failing unless `--strict-size`.
    let archive_warn = evaluate_staticlib_audit(
        Some((PathBuf::from("libironside_ui.a"), 12 * 1024 * 1024)),
        ARM64_STATICLIB_BUDGET_BYTES,
        false,
        false,
    );
    assert_eq!(archive_warn.status, "over_budget_unstripped_archive");
    assert_eq!(archive_warn.within_budget, Some(false));
    assert!(!archive_warn.failed_gate());

    let over_strict = evaluate_staticlib_audit(
        Some((PathBuf::from("C:\\out\\libironside_ui.a"), 9 * 1024 * 1024)),
        ARM64_STATICLIB_BUDGET_BYTES,
        true,
        false,
    );
    assert_eq!(over_strict.status, "over_budget");
    assert_eq!(over_strict.within_budget, Some(false));
    assert!(over_strict.failed_gate());
    let sample_slice = MinimalSliceDepAudit {
        package: MINIMAL_SLICE_PACKAGE,
        target: MINIMAL_SLICE_TARGET,
        features: MINIMAL_SLICE_FEATURES,
        transitive_crates: Some(165),
        desktop_default_crates: Some(298),
    };
    let strict_json = format_budget_json(
        !over_strict.failed_gate(),
        "release",
        true,
        &ParsedMetrics::new(),
        &over_strict,
        &sample_slice,
    );
    assert!(strict_json.contains("\"ok\":false"));
    assert!(strict_json.contains("\"within_budget\":false"));
    assert!(strict_json.contains("\"minimal_slice_deps\":{"));
    assert!(strict_json.contains("\"transitive_crates\":165"));
    assert!(strict_json.contains("\"pruned_crates\":133"));
    assert!(strict_json.contains("C:\\\\out\\\\libironside_ui.a"));

    let over_allowed = evaluate_staticlib_audit(
        Some((PathBuf::from("libironside_ui.a"), 9 * 1024 * 1024)),
        ARM64_STATICLIB_BUDGET_BYTES,
        true,
        true,
    );
    assert!(!over_allowed.failed_gate());
    assert!(format_staticlib_json(&over_allowed).contains("\"overrun_allowed\":true"));
}

#[test]
fn minimal_slice_dep_counter_deduplicates_and_formats_json() {
    let raw = "\
ironside-ui v0.6.0 (/workspace/crates/ui)
ironside-core v0.6.0 (/workspace/crates/core)
ironside-core v0.6.0 (/workspace/crates/core) (*)
serde v1.0.219
";
    assert_eq!(count_unique_crates_from_tree(raw), 3);

    let audit = MinimalSliceDepAudit {
        package: MINIMAL_SLICE_PACKAGE,
        target: MINIMAL_SLICE_TARGET,
        features: MINIMAL_SLICE_FEATURES,
        transitive_crates: Some(165),
        desktop_default_crates: Some(298),
    };
    assert_eq!(audit.pruned_crates(), Some(133));
    let json = format_minimal_slice_json(&audit);
    assert!(json.contains("\"features\":\"bitmap,mobile-bridge\""));
    assert!(json.contains("\"transitive_crates\":165"));
    assert!(json.contains("\"desktop_default_crates\":298"));
    assert!(json.contains("\"pruned_crates\":133"));
}
