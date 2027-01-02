use std::collections::BTreeSet;
use std::path::PathBuf;

use super::audit_governance_and_no_stub;
use super::no_stub::{verify_gpu_media_fallback_source, verify_matrix_no_stub_and_tiers};
use super::workspace_meta::{
    collect_workspace_publish_lists, verify_no_unused_workspace_internal_deps,
    verify_stability_contract,
};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn governance_and_no_stub_audit_passes_real_workspace() {
    let root = workspace_root();
    audit_governance_and_no_stub(&root)
        .expect("real workspace must pass governance, no-stub, and metadata audit");
}

#[test]
fn esp32_compile_error_marked_verified_is_rejected() {
    let clean_matrix = "\
Tier 1 / Tier 2 / Tier 3
| Platform / Target | Status | Maintenance Tier | Backend |
| --- | --- | --- | --- |
| Embedded MCU (`platform-shells/embedded/esp32`) | **Partial** (Host Verified; Board Pending) | **Tier 3** | test |
| GPU Renderer (`ironside-render-gpu`) | **Verified** (Apple Metal `IOSurface` Verified Zero-Copy) / **Partial** (Explicit Upload Fallback) | test |
";
    let stubs = vec![PathBuf::from(
        "platform-shells/embedded/esp32/bridge-esp-hal/src/bin/esp32_bridge.rs",
    )];
    assert!(verify_matrix_no_stub_and_tiers(clean_matrix, &stubs).is_ok());

    let false_verified =
        clean_matrix.replace("**Partial** (Host Verified; Board Pending)", "**Verified**");
    let err = verify_matrix_no_stub_and_tiers(&false_verified, &stubs).unwrap_err();
    assert!(err.contains("compile_error!") && err.contains("Verified"));

    let missing_fallback =
        clean_matrix.replace("Explicit Upload Fallback", "HAL seams compile-verified");
    let err = verify_matrix_no_stub_and_tiers(&missing_fallback, &stubs).unwrap_err();
    assert!(err.contains("Explicit Upload Fallback"));

    let missing_tier = clean_matrix.replace("Tier 1 / Tier 2 / Tier 3", "Tier 1 / Tier 2");
    let err = verify_matrix_no_stub_and_tiers(&missing_tier, &stubs).unwrap_err();
    assert!(err.contains("Tier 3"));
}

#[test]
fn gpu_media_guard_accepts_explicit_fallback_and_rejects_none_zero_copy_stubs() {
    let honest_src = r#"
use super::external::ExternalTextureFallbackReason;

pub fn validate_dmabuf_fd(native_handle: u64) -> Option<i32> {
    if native_handle == 0 {
        return None;
    }
    Some(native_handle as i32)
}

pub(crate) fn evaluate_dmabuf_rgba_fallback(native_handle: u64) -> ExternalTextureFallbackReason {
    let _ = native_handle;
    ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
        ExternalTexturePlatform::LinuxDmaBuf,
    )
}
"#;
    assert!(verify_gpu_media_fallback_source("linux_dmabuf.rs", honest_src).is_ok());

    let stub_src = r#"
use super::external::ExternalTextureFallbackReason;

pub(crate) fn try_import_dmabuf_zero_copy(native_handle: u64) -> Option<u32> {
    let _ = native_handle;
    None
}
"#;
    let err = verify_gpu_media_fallback_source("linux_dmabuf.rs", stub_src).unwrap_err();
    assert!(err.contains("try_import_dmabuf_zero_copy") && err.contains("Option"));

    let silent_none_src = r#"
use super::external::ExternalTextureFallbackReason;

pub(crate) fn resolve_native_surface(handle: u64) -> Option<u32> {
    if handle == 0 {
        return None;
    }
    None
}
"#;
    let err = verify_gpu_media_fallback_source("windows_dxgi.rs", silent_none_src).unwrap_err();
    assert!(err.contains("resolve_native_surface"));

    let missing_reason_src = "pub fn validate_handle(h: u64) -> Option<u64> { Some(h) }";
    let err = verify_gpu_media_fallback_source("android_ahb.rs", missing_reason_src).unwrap_err();
    assert!(err.contains("ExternalTextureFallbackReason"));
}

#[test]
fn unused_workspace_internal_dependency_guard_catches_orphans() {
    let root_toml = r#"
[workspace.dependencies]
ironside-core = { path = "crates/core", version = "0.6.0" }
ironside-render-pdf = { path = "crates/render/pdf", version = "0.6.0" }
serde = "1.0"
"#;
    let member_core = r#"
[package]
name = "ironside-core"
"#;
    let member_ui = r#"
[package]
name = "ironside-ui"
publish = false

[dependencies]
ironside-core.workspace = true
"#;
    let err = verify_no_unused_workspace_internal_deps(
        root_toml,
        &[("core", member_core), ("ui", member_ui)],
    )
    .unwrap_err();
    assert!(err.contains("ironside-render-pdf"));

    let clean_root = root_toml.replace(
        "ironside-render-pdf = { path = \"crates/render/pdf\", version = \"0.6.0\" }\n",
        "",
    );
    assert!(
        verify_no_unused_workspace_internal_deps(
            &clean_root,
            &[("core", member_core), ("ui", member_ui)],
        )
        .is_ok()
    );
}

#[test]
fn stability_contract_guard_rejects_count_and_crate_list_drift() {
    let members = [
        ("core", "[package]\nname = \"ironside-core\"\n"),
        ("ui", "[package]\nname = \"ironside-ui\"\npublish = false\n"),
    ];
    let (pub_set, priv_set) = collect_workspace_publish_lists(&members).unwrap();
    assert_eq!(pub_set, BTreeSet::from(["ironside-core".to_string()]));
    assert_eq!(priv_set, BTreeSet::from(["ironside-ui".to_string()]));

    let valid = "\
## Publishable Workspace Crates (1 Crates across Tiers 1–3)
| `ironside-core` | Layer 2 | core |

## Unpublished Internal / Application Facade Crates (`publish = false`, 1 Crates)
- `ironside-ui` — facade
";
    assert!(verify_stability_contract(valid, &pub_set, &priv_set).is_ok());

    let extra_ghost = valid.replace(
        "| `ironside-core` | Layer 2 | core |",
        "| `ironside-core` | Layer 2 | core |\n| `ironside` | Layer 5 | ghost |",
    );
    let err = verify_stability_contract(&extra_ghost, &pub_set, &priv_set).unwrap_err();
    assert!(err.contains("ironside"));

    let bad_count = valid.replace("(1 Crates", "(2 Crates");
    let err = verify_stability_contract(&bad_count, &pub_set, &priv_set).unwrap_err();
    assert!(err.contains("可发布标题数量"));
}

#[cfg(unix)]
#[test]
fn mobile_env_embedder_guards_reject_over_600_lines_and_business_hardcoding() {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let script = root.join("platform-shells/scripts/mobile_env/contracts.sh");
    let tmp = std::env::temp_dir().join(format!(
        "ironside_embedder_guard_neg_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("harmonyos/ironside/src/main/ets")).unwrap();
    fs::create_dir_all(tmp.join("ios")).unwrap();
    let _cleanup = Cleanup(tmp.clone());

    let clean_swift = tmp.join("ios/CleanHost.swift");
    fs::write(
        &clean_swift,
        "import Foundation\nfinal class CleanHost {}\n",
    )
    .unwrap();

    let mut script_src = fs::read_to_string(&script).expect("read check-mobile-env.sh");
    let contracts_script = script
        .parent()
        .expect("scripts dir")
        .join("mobile_env/contracts.sh");
    if contracts_script.is_file() {
        script_src.push('\n');
        script_src.push_str(&fs::read_to_string(&contracts_script).expect("read contracts.sh"));
    }
    // Extract and run the real shipped bash functions from check-mobile-env.sh against temp dirs.
    let run_guard = |fn_name: &str, args: &str| {
        let header = format!("{fn_name}() {{");
        let start = script_src
            .find(&header)
            .unwrap_or_else(|| panic!("missing function {fn_name}"));
        let rest = &script_src[start..];
        let end = rest
            .find("\nPYEOF\n}\n")
            .unwrap_or_else(|| panic!("unterminated function {fn_name}"));
        let fn_body = &rest[..end + "\nPYEOF\n}\n".len()];
        let cmd = format!("set -euo pipefail\n{fn_body}\n{fn_name} {args}\n");
        Command::new("bash")
            .args(["-c", &cmd])
            .output()
            .expect("invoke guard function")
    };

    let pass_lines = run_guard(
        "check_non_rust_embedder_line_ceiling",
        &format!("'{}' 600", tmp.display()),
    );
    assert!(pass_lines.status.success(), "clean fixture should pass");

    let over_ets = tmp.join("harmonyos/ironside/src/main/ets/TooBig.ets");
    fs::write(&over_ets, "// line\n".repeat(605)).unwrap();
    let fail_lines = run_guard(
        "check_non_rust_embedder_line_ceiling",
        &format!("'{}' 600", tmp.display()),
    );
    assert!(!fail_lines.status.success(), "605-line file must fail");
    let stderr_lines = String::from_utf8_lossy(&fail_lines.stderr);
    assert!(stderr_lines.contains("605 lines > 600"), "{stderr_lines}");

    let pass_decouple = run_guard(
        "check_generic_embedder_decoupling",
        &format!("'{}'", tmp.display()),
    );
    assert!(pass_decouple.status.success(), "clean fixture should pass");

    let bad_swift = tmp.join("ios/BadGenericHost.swift");
    fs::write(&bad_swift, "let bar = IronsideGlassTabBar()\n").unwrap();
    let fail_decouple = run_guard(
        "check_generic_embedder_decoupling",
        &format!("'{}'", tmp.display()),
    );
    assert!(
        !fail_decouple.status.success(),
        "IronsideGlassTabBar in generic host must fail"
    );
    let stderr_decouple = String::from_utf8_lossy(&fail_decouple.stderr);
    assert!(
        stderr_decouple.contains("IronsideGlassTabBar"),
        "{stderr_decouple}"
    );
}
