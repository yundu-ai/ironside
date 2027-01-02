use std::fs;

use crate::cli::args::ProjectTemplate;
use crate::cli::output::IoContext;

use super::{run_new_in, validate_project_name};

#[test]
fn validates_crate_names_strictly() {
    assert_eq!(validate_project_name("my-app").unwrap(), "my-app");
    assert_eq!(validate_project_name("Demo_1").unwrap(), "demo_1");
    assert!(validate_project_name("").is_err());
    assert!(validate_project_name("123bad").is_err());
    assert!(validate_project_name("../escape").is_err());
}

#[test]
fn scaffolds_all_three_templates_against_single_public_entry_crate() {
    let tmp = std::env::temp_dir().join(format!("ironside_scaffold_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    for (name, tpl) in [
        ("app_min", ProjectTemplate::Minimal),
        ("app_agent", ProjectTemplate::DesktopAgent),
        ("app_six", ProjectTemplate::SixPlatform),
    ] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = IoContext::new(true, &mut out, &mut err);
        let code = run_new_in(&mut ctx, name, tpl, &tmp);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let parsed: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(parsed["ok"], true);

        let proj = tmp.join(name);
        let cargo_toml = fs::read_to_string(proj.join("Cargo.toml")).unwrap();
        assert!(
            cargo_toml.contains("ironside = "),
            "{name} Cargo.toml must depend on single public entry crate `ironside`"
        );
        assert!(
            !cargo_toml.contains("ironside-ui"),
            "{name} Cargo.toml must never depend on unpublished `ironside-ui`"
        );
        let main_src = fs::read_to_string(proj.join("src/main.rs")).unwrap();
        assert!(main_src.lines().count() <= 500);
        assert!(proj.join("src/tests.rs").exists());
    }

    let min_main = fs::read_to_string(tmp.join("app_min/src/main.rs")).unwrap();
    assert!(
        min_main.lines().count() <= 25,
        "minimal src/main.rs must be <= 25 lines, got {}",
        min_main.lines().count()
    );
    assert!(min_main.contains("use ironside::prelude::*;"));
    assert!(min_main.contains("rsx!"));
    assert!(min_main.contains("run_window"));

    let six_main = fs::read_to_string(tmp.join("app_six/src/main.rs")).unwrap();
    assert!(!six_main.contains("let _view"));
    assert!(six_main.contains("platform::launch_app"));
    assert!(tmp.join("app_six/ironside.platforms.json").exists());
    assert!(tmp.join("app_six/assets/shared/theme.tokens.json").exists());
    for rel in [
        "src/app/mod.rs",
        "src/app/state.rs",
        "src/app/view.rs",
        "src/platform/mod.rs",
        "src/platform/ios.rs",
        "src/platform/android.rs",
        "src/platform/harmonyos.rs",
        "src/platform/desktop.rs",
    ] {
        let p = tmp.join("app_six").join(rel);
        assert!(p.exists(), "missing six-platform slice file {rel}");
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.lines().count() <= 500);
        assert!(
            !text.contains("pub fn init() {}"),
            "{rel} must not contain empty init() stub"
        );
    }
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
        let p = tmp.join("app_six").join(rel);
        assert!(p.exists(), "missing six-platform harmonyos file {rel}");
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.lines().count() <= 500);
        for forbidden in ["ArkWeb", "WebView", "webview"] {
            assert!(
                !text.contains(forbidden),
                "{rel} must stay zero ArkWeb/DOM (found {forbidden})"
            );
        }
    }
    let harmonyos_entry_pkg =
        fs::read_to_string(tmp.join("app_six/harmonyos/entry/oh-package.json5")).unwrap();
    let harmonyos_entry_json: serde_json::Value =
        serde_json::from_str(&harmonyos_entry_pkg).unwrap();
    assert_eq!(
        harmonyos_entry_json["dependencies"]["@ironside/shell"],
        "file:../vendor/ironside.har"
    );
    let harmonyos_page =
        fs::read_to_string(tmp.join("app_six/harmonyos/entry/src/main/ets/pages/Index.ets"))
            .unwrap();
    assert!(harmonyos_page.contains("import { IronsideHostView } from '@ironside/shell';"));
    let harmonyos_app =
        fs::read_to_string(tmp.join("app_six/harmonyos/AppScope/app.json5")).unwrap();
    assert!(harmonyos_app.contains("com.example.appsix"));
    let manifest = fs::read_to_string(tmp.join("app_six/ironside.platforms.json")).unwrap();
    let manifest_json: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert!(
        manifest_json["commands"]["harmonyos_build_hap"]
            .as_str()
            .is_some_and(|c| c.contains("harmonyos/scripts/build-hap.sh"))
    );
    let _ = fs::remove_dir_all(&tmp);
}
