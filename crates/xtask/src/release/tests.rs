use super::layering::{
    extract_normal_dep_names, validate_layer4_deps, verify_layer4_no_lateral_deps,
};
use super::preview_guard::{
    audit_preview_zero_residue, find_preview_markers_in_manifest,
    verify_debug_crate_zero_deps_toml, verify_package_output_no_preview_residue,
    verify_release_manifest_no_preview_residue, verify_ui_cargo_toml_no_default_preview,
};
use super::residue::{
    find_debug_in_cargo_tree, scan_bytes_for_debug_residue, verify_binary_no_debug_residue,
    verify_workspace_release_residue,
};
use super::version::{
    CliCommand, ReleaseArgs, bump_workspace_cargo_toml, parse_args, validate_semver,
};
use super::web_guard::{
    FORBIDDEN_WEB_DOM_CRATES, MOBILE_FORBIDDEN_CRATES, find_forbidden_crates_in_cargo_tree,
    find_forbidden_web_deps_in_cargo_tree, line_references_crate,
    scan_package_dir_for_web_artifacts, verify_mobile_zero_winit,
    verify_package_output_no_web_artifacts, verify_workspace_no_web_dom_deps,
};

#[test]
fn validate_semver_accepts_valid_and_rejects_invalid() {
    assert!(validate_semver("0.3.0").is_ok());
    assert!(validate_semver("1.2.3-alpha.1").is_ok());
    assert!(validate_semver("0.10.0-rc.2").is_ok());

    let err = validate_semver("v0.3.0").unwrap_err();
    assert!(err.contains("0.3.0"));
    for bad in ["0.3", "0.3.x", "0.3.0-", ""] {
        assert!(validate_semver(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn parse_args_handles_help_flags_and_conflicts() {
    assert_eq!(parse_args(&[]), Ok(CliCommand::Help));
    assert_eq!(
        parse_args(&["release".into(), "0.3.0".into(), "--dry-run".into()]),
        Ok(CliCommand::Release(ReleaseArgs {
            version: "0.3.0".into(),
            dry_run: true,
            push: false,
        }))
    );
    assert_eq!(
        parse_args(&["release".into(), "0.3.0-alpha.1".into(), "--push".into()]),
        Ok(CliCommand::Release(ReleaseArgs {
            version: "0.3.0-alpha.1".into(),
            dry_run: false,
            push: true,
        }))
    );
    assert!(
        parse_args(&[
            "release".into(),
            "0.3.0".into(),
            "--dry-run".into(),
            "--push".into()
        ])
        .is_err()
    );
    assert!(parse_args(&["unknown".into()]).is_err());
}

#[test]
fn bump_workspace_cargo_toml_updates_only_workspace_and_ironside_deps() {
    let sample = "\
[workspace]
resolver = \"3\"

[workspace.package]
version = \"0.2.0\"
edition = \"2024\"
rust-version = \"1.85\"

[workspace.dependencies]
# Internal
ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.2.0\" }
ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.2.0\" }

# External (must stay untouched)
winit = \"0.30\"
some-dep = { version = \"1.2.3\" }
";

    let (updated, count) = bump_workspace_cargo_toml(sample, "0.3.0").unwrap();
    assert_eq!(count, 2);
    assert!(updated.contains("version = \"0.3.0\"\nedition = \"2024\""));
    assert!(updated.contains(
        "ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.3.0\" }"
    ));
    assert!(updated.contains(
        "ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.3.0\" }"
    ));
    assert!(updated.contains("winit = \"0.30\""));
    assert!(updated.contains("some-dep = { version = \"1.2.3\" }"));
    assert!(updated.contains("# External (must stay untouched)"));
}

#[test]
fn release_residue_scanner_detects_debug_markers_and_passes_clean_artifacts() {
    let clean_tree = "ironside-reactivity v0.6.0\nironside-core v0.6.0\n└── serde v1.0.0\n";
    assert!(find_debug_in_cargo_tree(clean_tree).is_empty());

    let leaky_tree = "ironside-core v0.6.0\n└── ironside-debug v0.6.0\n";
    let hits = find_debug_in_cargo_tree(leaky_tree);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].contains("ironside-debug"));

    assert!(scan_bytes_for_debug_residue(b"normal release binary payload").is_empty());
    let byte_hits = scan_bytes_for_debug_residue(b"prefix ironside_debug::ring DebugRingBuffer");
    assert!(byte_hits.contains(&"ironside_debug::"));
    assert!(byte_hits.contains(&"DebugRingBuffer"));

    // Verify file-based helper catches dirty bytes and passes clean bytes.
    let tmp =
        std::env::temp_dir().join(format!("ironside-residue-test-{}.bin", std::process::id()));
    std::fs::write(&tmp, b"clean release executable bytes").expect("write clean file");
    assert!(verify_binary_no_debug_residue(&tmp).is_ok());

    std::fs::write(&tmp, b"leaked IRONSIDE_DEBUG env marker").expect("write dirty file");
    assert!(verify_binary_no_debug_residue(&tmp).is_err());

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn layer4_topology_guard_allows_widget_macros_and_blocks_lateral_or_upward_deps() {
    let sample = r#"
[package]
name = "ironside-widget"

[dependencies]
ironside-core = { workspace = true }
ironside-widget-macros = { workspace = true }

[dev-dependencies]
ironside-devtools = { workspace = true }
"#;
    let deps = extract_normal_dep_names(sample);
    assert_eq!(deps, vec!["ironside-core", "ironside-widget-macros"]);
    assert!(validate_layer4_deps("ironside-widget", &deps).is_empty());

    let bad_lateral = vec!["ironside-render-gpu".to_string()];
    assert!(!validate_layer4_deps("ironside-widget", &bad_lateral).is_empty());

    let bad_upward = vec!["ironside-devtools".to_string()];
    assert!(!validate_layer4_deps("ironside-protocol", &bad_upward).is_empty());

    let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    verify_layer4_no_lateral_deps(&workspace_root).expect("real workspace Layer 4 must be clean");
}

#[test]
fn production_web_dom_guard_uses_exact_tokens_blocks_artifacts_and_passes_workspace() {
    let clean_tree = "\
ironside-ui v0.6.0
├── ironside-platform v0.6.0
├── foo-wry v0.1.0
├── my_wry v0.2.0
├── wry-extra v0.3.0
├── not-web-sys v1.0.0
├── custom_js-sys v0.4.0
└── wgpu v26.0.0
";
    assert!(
        find_forbidden_web_deps_in_cargo_tree(clean_tree).is_empty(),
        "prefix/suffix collisions like foo-wry v0.1.0 must not false-positive"
    );
    assert!(!line_references_crate("├── foo-wry v0.1.0", "wry"));
    assert!(line_references_crate("├── wry v0.50.0", "wry"));
    assert!(line_references_crate("wry v0.50.0", "wry"));

    let leaky_tree = "\
ironside-ui v0.6.0
├── web-sys v0.3.77
├── wasm-bindgen v0.2.100
├── wasm-bindgen-futures v0.4.50
├── js-sys v0.3.77
├── wry v0.50.0
├── webkit2gtk v2.0.1
├── webview2-com v0.33.0
└── tauri-runtime-wry v2.0.0
";
    let hits = find_forbidden_web_deps_in_cargo_tree(leaky_tree);
    assert_eq!(hits.len(), FORBIDDEN_WEB_DOM_CRATES.len());

    let tmp_dir =
        std::env::temp_dir().join(format!("ironside-web-guard-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(tmp_dir.join("Contents/MacOS")).expect("create staged bundle");
    std::fs::write(tmp_dir.join("Contents/Info.plist"), "<plist/>").expect("write plist");
    assert!(verify_package_output_no_web_artifacts(&tmp_dir).is_ok());

    std::fs::write(tmp_dir.join("Contents/index.html"), "<html/>").expect("write forbidden html");
    std::fs::write(tmp_dir.join("Contents/app.wasm"), b"wasm").expect("write forbidden wasm");
    let offenders = scan_package_dir_for_web_artifacts(&tmp_dir).expect("scan offenders");
    assert_eq!(offenders.len(), 2);
    assert!(verify_package_output_no_web_artifacts(&tmp_dir).is_err());
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    verify_workspace_no_web_dom_deps(&workspace_root)
        .expect("real workspace production packages must have zero Web DOM/WebView deps");
    verify_workspace_release_residue(&workspace_root)
        .expect("real workspace default builds must have zero ironside-debug residue");
}

#[test]
fn mobile_zero_winit_guard_uses_exact_tokens_and_passes_real_workspace() {
    let clean_tree = "ironside-ui v0.6.0\n├── foo-winit v0.1.0\n└── ironside-core v0.6.0\n";
    assert!(find_forbidden_crates_in_cargo_tree(clean_tree, MOBILE_FORBIDDEN_CRATES).is_empty());

    let leaky_tree = "ironside-ui v0.6.0\n├── winit v0.30.9\n└── wasm-bindgen v0.2.100\n";
    let hits = find_forbidden_crates_in_cargo_tree(leaky_tree, MOBILE_FORBIDDEN_CRATES);
    assert_eq!(hits.len(), 2);
    assert!(hits[0].contains("winit"));
    assert!(hits[1].contains("wasm-bindgen"));

    let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    verify_mobile_zero_winit(&workspace_root)
        .expect("mobile minimal builds must contain zero winit and zero Web/DOM crates");
}

#[test]
fn preview_zero_residue_audit_passes_real_workspace() {
    let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    audit_preview_zero_residue(&workspace_root)
        .expect("real workspace must pass preview zero-residue audit");
}

#[test]
fn preview_zero_residue_guards_reject_debug_deps_and_ui_default_devtools() {
    let clean_debug = "[package]\nname = \"ironside-debug\"\n\n[dependencies]\n";
    assert!(verify_debug_crate_zero_deps_toml(clean_debug).is_ok());

    let dirty_debug = "[package]\nname = \"ironside-debug\"\n\n[dependencies]\nserde = \"1\"\n";
    let err = verify_debug_crate_zero_deps_toml(dirty_debug).unwrap_err();
    assert!(err.contains("ironside-debug") && err.contains("serde"));

    let clean_ui = r#"
[features]
default = ["bitmap", "desktop-winit"]
debug = ["dep:ironside-debug", "dep:ironside-devtools"]

[dependencies]
ironside-debug = { workspace = true, optional = true }
ironside-devtools = { workspace = true, optional = true }
"#;
    assert!(verify_ui_cargo_toml_no_default_preview(clean_ui).is_ok());

    let default_debug_ui = r#"
[features]
default = ["bitmap", "debug"]

[dependencies]
ironside-devtools = { workspace = true, optional = true }
"#;
    assert!(verify_ui_cargo_toml_no_default_preview(default_debug_ui).is_err());

    let non_optional_devtools_ui = r#"
[features]
default = ["bitmap"]

[dependencies]
ironside-devtools = { workspace = true }
"#;
    let err = verify_ui_cargo_toml_no_default_preview(non_optional_devtools_ui).unwrap_err();
    assert!(err.contains("ironside-devtools") && err.contains("optional = true"));
}

#[test]
fn preview_manifest_guard_blocks_injected_preview_host_and_local_network_markers() {
    // Structured artifact-manifest.json declaring forbidden_deps must not false-positive.
    let clean_manifest = r#"{
  "audits": {
    "zero_preview_residue": "enforced",
    "forbidden_deps": ["ironside-debug", "ironside-devtools"]
  },
  "staged_files": ["include/IronsideBridge.h"]
}"#;
    assert!(find_preview_markers_in_manifest(clean_manifest).is_empty());
    assert!(
        verify_release_manifest_no_preview_residue("artifact-manifest.json", clean_manifest)
            .is_ok()
    );

    // Injecting IronsidePreviewHost or NSLocalNetworkUsageDescription must fail loudly.
    let poisoned_plist = r#"
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Demo</string>
  <key>NSLocalNetworkUsageDescription</key><string>Preview LAN</string>
</dict></plist>
"#;
    let plist_err =
        verify_release_manifest_no_preview_residue("Info.plist", poisoned_plist).unwrap_err();
    assert!(plist_err.contains("NSLocalNetworkUsageDescription"));

    let poisoned_manifest = r#"{
  "audits": { "forbidden_deps": ["ironside-devtools"] },
  "staged_files": ["swift/IronsidePreviewHost.swift"]
}"#;
    let manifest_err =
        verify_release_manifest_no_preview_residue("artifact-manifest.json", poisoned_manifest)
            .unwrap_err();
    assert!(manifest_err.contains("IronsidePreviewHost"));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ironside-preview-guard-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(tmp_dir.join("Contents")).expect("create staged dir");
    std::fs::write(tmp_dir.join("Contents/Info.plist"), poisoned_plist).expect("write plist");
    let dir_err = verify_package_output_no_preview_residue(&[tmp_dir.as_path()]).unwrap_err();
    assert!(dir_err.contains("NSLocalNetworkUsageDescription"));

    // Binary scanner must also reject preview host symbols.
    let tmp_bin = tmp_dir.join("app.bin");
    std::fs::write(&tmp_bin, b"\x7fELF IronsidePreviewHost").expect("write bin");
    assert!(verify_binary_no_debug_residue(&tmp_bin).is_err());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
