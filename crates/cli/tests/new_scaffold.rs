use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

fn is_bin() -> &'static str {
    env!("CARGO_BIN_EXE_is")
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn publishable_patch_block(root: &Path) -> String {
    let entries = [
        ("ironside-reactivity", "crates/reactivity"),
        ("ironside-debug", "crates/debug"),
        ("ironside-core", "crates/core"),
        ("ironside-kernel", "crates/kernel"),
        ("ironside-engine", "crates/engine"),
        ("ironside-platform", "crates/platform"),
        ("ironside-render-gpu", "crates/render/gpu"),
        ("ironside-render-software", "crates/render/software"),
        ("ironside-render-terminal", "crates/render/terminal"),
        ("ironside-render-pdf", "crates/render/pdf"),
        ("ironside-render-embedded", "crates/render/embedded"),
        ("ironside-widget-macros", "crates/widget-macros"),
        ("ironside-widget", "crates/widget"),
        ("ironside-protocol", "crates/protocol"),
        ("ironside-devtools", "crates/devtools"),
        ("ironside", "crates/ironside"),
    ];
    let mut block = String::from("\n[patch.crates-io]\n");
    for (name, rel) in entries {
        let abs = root.join(rel);
        let quoted = serde_json::to_string(&abs.display().to_string()).expect("quote path");
        block.push_str(&format!("{name} = {{ path = {quoted} }}\n"));
    }
    block
}

fn append_candidate_patches(project_dir: &Path, root: &Path) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(project_dir.join("Cargo.toml"))
        .expect("open generated Cargo.toml");
    file.write_all(publishable_patch_block(root).as_bytes())
        .expect("append [patch.crates-io]");
}

#[test]
fn is_new_scaffolds_all_three_templates_with_valid_json_and_500_line_compliance() {
    let base = std::env::temp_dir().join(format!("ironside_is_new_e2e_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("create temp base");

    for (name, template) in [
        ("demo-min", "minimal"),
        ("demo-agent", "desktop-agent"),
        ("demo-six", "six-platform"),
    ] {
        let out = Command::new(is_bin())
            .args([
                "--json",
                "new",
                name,
                "--template",
                template,
                "--dir",
                base.to_str().unwrap(),
            ])
            .output()
            .expect("spawn is new");
        assert!(
            out.status.success(),
            "`is new {name} --template {template}` failed: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let json: serde_json::Value =
            serde_json::from_slice(&out.stdout).expect("valid JSON envelope");
        assert_eq!(json["ok"], true, "json={json}");

        let proj = base.join(name);
        let cargo_toml = fs::read_to_string(proj.join("Cargo.toml")).unwrap();
        assert!(
            cargo_toml.contains("ironside = "),
            "{name} Cargo.toml must depend on single public entry crate `ironside`"
        );
        assert!(
            !cargo_toml.contains("ironside-ui"),
            "{name} Cargo.toml must never depend on unpublished `ironside-ui`"
        );
        assert!(proj.join("src/main.rs").exists());
        assert!(proj.join("src/tests.rs").exists());
        let main_src = fs::read_to_string(proj.join("src/main.rs")).unwrap();
        assert!(
            main_src.lines().count() <= 500,
            "generated src/main.rs exceeds 500 lines"
        );
    }

    let min_main = fs::read_to_string(base.join("demo-min/src/main.rs")).unwrap();
    assert!(
        min_main.lines().count() <= 25,
        "minimal src/main.rs must be <= 25 lines, got {}",
        min_main.lines().count()
    );
    assert!(min_main.contains("use ironside::prelude::*;"));
    assert!(min_main.contains("rsx!"));
    assert!(min_main.contains("run_window"));

    // Verify ADR-0043 standard single-crate Platform Slice structure for `six-platform`.
    let six = base.join("demo-six");
    for rel in [
        "src/app/mod.rs",
        "src/app/state.rs",
        "src/app/view.rs",
        "src/platform/mod.rs",
        "src/platform/ios.rs",
        "src/platform/android.rs",
        "src/platform/harmonyos.rs",
        "src/platform/desktop.rs",
        "ironside.platforms.json",
        "assets/shared/theme.tokens.json",
    ] {
        let file = six.join(rel);
        assert!(file.exists(), "missing expected ADR-0043 file: {rel}");
        let text = fs::read_to_string(&file).expect("read scaffold file");
        assert!(
            text.lines().count() <= 500,
            "generated {rel} exceeds 500 lines"
        );
        assert!(
            !text.contains("pub fn init() {}"),
            "{rel} must not contain empty init() stub"
        );
    }

    let six_main = fs::read_to_string(six.join("src/main.rs")).unwrap();
    assert!(!six_main.contains("let _view"));
    assert!(six_main.contains("platform::launch_app"));

    // Shared `src/app/` carries pure `KernelApp` + `rsx!` with zero compile-time OS SDK cfg gates.
    let app_state = fs::read_to_string(six.join("src/app/state.rs")).unwrap();
    let app_view = fs::read_to_string(six.join("src/app/view.rs")).unwrap();
    assert!(app_state.contains("impl KernelApp for"));
    assert!(app_view.contains("rsx!"));
    assert!(!app_state.contains("target_os"));
    assert!(!app_view.contains("target_os"));

    // Platform dispatcher strictly gates ios/android/harmonyos/desktop slices at compile time.
    let platform_mod = fs::read_to_string(six.join("src/platform/mod.rs")).unwrap();
    assert!(platform_mod.contains(r#"#[cfg(target_os = "ios")]"#));
    assert!(platform_mod.contains(r#"#[cfg(target_os = "android")]"#));
    assert!(platform_mod.contains(r#"#[cfg(target_env = "ohos")]"#));
    assert!(platform_mod.contains("mod desktop;"));

    // Cargo.toml declares target-isolated dependency tables.
    let cargo_toml = fs::read_to_string(six.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains(r#"[target.'cfg(target_os = "ios")'.dependencies]"#));
    assert!(cargo_toml.contains(r#"[target.'cfg(target_os = "android")'.dependencies]"#));
    assert!(cargo_toml.contains(r#"[target.'cfg(target_env = "ohos")'.dependencies]"#));
    assert!(cargo_toml.contains(r#"[target.'cfg(target_os = "macos")'.dependencies]"#));
    assert!(cargo_toml.contains(r#"[target.'cfg(target_os = "windows")'.dependencies]"#));

    // HarmonyOS ArkUI entry consumes @ironside/shell via an ohpm local HAR dependency.
    for rel in [
        "harmonyos/oh-package.json5",
        "harmonyos/build-profile.json5",
        "harmonyos/hvigorfile.ts",
        "harmonyos/hvigor/hvigor-config.json5",
        "harmonyos/AppScope/app.json5",
        "harmonyos/entry/oh-package.json5",
        "harmonyos/entry/build-profile.json5",
        "harmonyos/entry/hvigorfile.ts",
        "harmonyos/entry/src/main/module.json5",
        "harmonyos/entry/src/main/ets/entryability/EntryAbility.ets",
        "harmonyos/entry/src/main/ets/pages/Index.ets",
        "harmonyos/scripts/stage-shell-har.sh",
        "harmonyos/scripts/build-hap.sh",
        "harmonyos/README.md",
    ] {
        let file = six.join(rel);
        assert!(file.exists(), "missing generated HarmonyOS file: {rel}");
        let text = fs::read_to_string(&file).expect("read HarmonyOS scaffold file");
        assert!(
            text.lines().count() <= 500,
            "generated {rel} exceeds 500 lines"
        );
        assert!(!text.contains("ArkWeb"));
        assert!(!text.contains("WebView"));
        assert!(!text.contains("webview"));
    }
    let oh_package = fs::read_to_string(six.join("harmonyos/entry/oh-package.json5")).unwrap();
    let oh_package_json: serde_json::Value = serde_json::from_str(&oh_package).unwrap();
    assert_eq!(
        oh_package_json["dependencies"]["@ironside/shell"],
        "file:../vendor/ironside.har"
    );
    let harmonyos_page =
        fs::read_to_string(six.join("harmonyos/entry/src/main/ets/pages/Index.ets")).unwrap();
    assert!(harmonyos_page.contains("import { IronsideHostView } from '@ironside/shell';"));
    let harmonyos_readme = fs::read_to_string(six.join("harmonyos/README.md")).unwrap();
    assert!(harmonyos_readme.contains("ohpm install --all"));
    assert!(harmonyos_readme.contains("hvigorw assembleHap"));
    assert!(
        harmonyos_readme.contains("platform-shells/scripts/build-harmonyos.sh --har --release")
    );

    // Invalid project name fails cleanly with structured JSON error.
    let bad = Command::new(is_bin())
        .args([
            "--json",
            "new",
            "123-invalid",
            "--dir",
            base.to_str().unwrap(),
        ])
        .output()
        .expect("spawn bad is new");
    assert!(!bad.status.success());
    let err_json: serde_json::Value =
        serde_json::from_slice(&bad.stdout).expect("valid JSON error envelope");
    assert_eq!(err_json["ok"], false);

    let _ = fs::remove_dir_all(&base);
}

struct TempDirCleanup(std::path::PathBuf);

impl Drop for TempDirCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn out_of_repo_scaffolds_compile_test_and_run_against_local_candidate_patches() {
    let root = workspace_root();
    let base = std::env::temp_dir().join(format!(
        "ironside_out_of_repo_blackbox_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("create isolated temp dir");
    let _cleanup = TempDirCleanup(base.clone());
    let shared_target = base.join("shared-target");

    for (name, template) in [
        ("ext-minimal", "minimal"),
        ("ext-agent", "desktop-agent"),
        ("ext-six", "six-platform"),
    ] {
        let scaffold_out = Command::new(is_bin())
            .args([
                "--json",
                "new",
                name,
                "--template",
                template,
                "--dir",
                base.to_str().unwrap(),
            ])
            .output()
            .expect("spawn is new");
        assert!(
            scaffold_out.status.success(),
            "`is new {name} --template {template}` failed: {}",
            String::from_utf8_lossy(&scaffold_out.stderr)
        );

        let proj = base.join(name);
        let original_toml = fs::read_to_string(proj.join("Cargo.toml")).unwrap();
        assert!(original_toml.contains("ironside = "));
        assert!(!original_toml.contains("ironside-ui"));
        assert!(!original_toml.contains("path ="));

        append_candidate_patches(&proj, &root);

        let test_out = Command::new("cargo")
            .args(["test", "--offline"])
            .current_dir(&proj)
            .env("CARGO_TARGET_DIR", &shared_target)
            .output()
            .expect("run cargo test --offline");
        assert!(
            test_out.status.success(),
            "out-of-repo `cargo test --offline` failed for `{template}`:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&test_out.stdout),
            String::from_utf8_lossy(&test_out.stderr)
        );

        let run_out = Command::new("cargo")
            .args(["run", "--offline"])
            .current_dir(&proj)
            .env("CARGO_TARGET_DIR", &shared_target)
            .env("IRONSIDE_HEADLESS", "1")
            .output()
            .expect("run IRONSIDE_HEADLESS=1 cargo run --offline");
        assert!(
            run_out.status.success(),
            "out-of-repo `IRONSIDE_HEADLESS=1 cargo run --offline` failed for `{template}`:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&run_out.stdout),
            String::from_utf8_lossy(&run_out.stderr)
        );
        let stdout = String::from_utf8_lossy(&run_out.stdout);
        assert!(
            stdout.contains("Ironside headless session verified:"),
            "expected headless first-frame verification output for `{template}`, got: {stdout}"
        );
        assert!(
            !stdout.contains("accesskit_nodes=0"),
            "default desktop build for `{template}` must export non-empty AccessKit tree: {stdout}"
        );

        if template == "desktop-agent" {
            let headless_out = Command::new("cargo")
                .args(["run", "--offline", "--", "--headless"])
                .current_dir(&proj)
                .env("CARGO_TARGET_DIR", &shared_target)
                .output()
                .expect("run desktop-agent --headless");
            assert!(
                headless_out.status.success(),
                "desktop-agent `--headless` failed:\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&headless_out.stdout),
                String::from_utf8_lossy(&headless_out.stderr)
            );
            let h_stdout = String::from_utf8_lossy(&headless_out.stdout);
            assert!(
                h_stdout.contains("Desktop Agent Kernel ready: revision=1, nodes=3"),
                "unexpected desktop-agent --headless output: {h_stdout}"
            );
        }
    }

    let _ = fs::remove_dir_all(&base);
}
