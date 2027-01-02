#![cfg(feature = "hot-reload")]

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ironside_core::agent::{
    ActionRequest, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::i18n::{I18nBundle, LocaleId};
use ironside_core::style::Color;
use ironside_core::theme::ThemeTokens;
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelConfig};
use ironside_reactivity::ReadSignal;
use ironside_ui::hot_reload::{
    AssetHotReloader, AssetPayload, AssetRegistry, RecordedAction, RestartRestoreOutcome,
    RestartSnapshot, TransientUiState,
};
use ironside_ui::todo_app::TodoKernelApp;
use ironside_widget::{col, text};
use serde_json::json;

fn temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("ironside_hr_e2e_{}_{tag}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct ReactiveAssetView {
    theme: ReadSignal<ThemeTokens>,
    i18n: ReadSignal<I18nBundle>,
    assets: ReadSignal<AssetRegistry>,
    mounts: Rc<Cell<usize>>,
    unmounts: Rc<Cell<usize>>,
}

impl Component for ReactiveAssetView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = self.theme.get();
        let bundle = self.i18n.get();
        let registry = self.assets.get();
        let title = bundle.t(&LocaleId::new("zh-CN"), "hero.title");
        let badge_bytes = match registry.get("badge").map(|e| &e.payload) {
            Some(AssetPayload::Raster { bytes, .. }) => bytes.len(),
            _ => 0,
        };
        let icon_len = match registry.get("icon").map(|e| &e.payload) {
            Some(AssetPayload::Svg(svg)) => svg.len(),
            _ => 0,
        };
        col(vec![
            text(format!(
                "accent=#{:02X}{:02X}{:02X}",
                tokens.accent_primary.r, tokens.accent_primary.g, tokens.accent_primary.b
            )),
            text(format!("i18n={title}")),
            text(format!("badge={badge_bytes}:icon={icon_len}")),
        ])
    }

    fn on_mount(&mut self) {
        self.mounts.set(self.mounts.get() + 1);
    }

    fn on_unmount(&mut self) {
        self.unmounts.set(self.unmounts.get() + 1);
    }
}

fn mount_todo_kernel() -> Result<AgentKernel<TodoKernelApp>, String> {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Human,
        })
        .with_action_pattern("todo.*"),
    );
    AgentKernel::mount_with_config(
        TodoKernelApp::new(),
        KernelConfig {
            policy,
            ..KernelConfig::default()
        },
    )
    .map_err(|e| e.to_string())
}

fn sample_png(extra_payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0u8; 16]);
    bytes.extend_from_slice(extra_payload);
    bytes
}

#[test]
fn level1_hot_reload_refreshes_tokens_i18n_and_images_via_signals_within_50ms_without_restart() {
    let dir = temp_dir("l1");
    let token_path = dir.join("theme.tokens.json");
    let i18n_path = dir.join("messages.json");
    let png_path = dir.join("badge.png");
    let svg_path = dir.join("icon.svg");

    fs::write(
        &token_path,
        r##"{"base":"dark","accent_primary":"#22C55E"}"##,
    )
    .unwrap();
    fs::write(
        &i18n_path,
        r##"{"fallback_locale":"en","locales":{"en":{"hero.title":"Hello"},"zh-CN":{"hero.title":"初始标题"}}}"##,
    )
    .unwrap();
    let png_v1 = sample_png(b"v1");
    let svg_v1 = r#"<svg viewBox="0 0 16 16"></svg>"#;
    fs::write(&png_path, &png_v1).unwrap();
    fs::write(&svg_path, svg_v1).unwrap();

    let mut reloader = AssetHotReloader::new().with_sync_global_theme(false);
    reloader.watch_theme_file(&token_path).unwrap();
    reloader.watch_i18n_file(None, &i18n_path).unwrap();
    reloader.watch_asset_file("badge", &png_path).unwrap();
    reloader.watch_asset_file("icon", &svg_path).unwrap();

    let mounts = Rc::new(Cell::new(0));
    let unmounts = Rc::new(Cell::new(0));
    let mut rt = Runtime::new();
    rt.mount(ReactiveAssetView {
        theme: reloader.theme_signal(),
        i18n: reloader.i18n_signal(),
        assets: reloader.assets_signal(),
        mounts: Rc::clone(&mounts),
        unmounts: Rc::clone(&unmounts),
    });

    let initial_tree = format!("{:?}", rt.widget_tree().unwrap());
    assert!(initial_tree.contains("accent=#22C55E"));
    assert!(initial_tree.contains("i18n=初始标题"));
    assert!(initial_tree.contains(&format!("badge={}:icon={}", png_v1.len(), svg_v1.len())));
    assert_eq!(mounts.get(), 1);
    assert_eq!(unmounts.get(), 0);

    // Edit external theme tokens, i18n messages, PNG raster asset, and SVG vector asset on disk.
    fs::write(
        &token_path,
        r##"{"base":"dark","accent_primary":"#F97316"}"##,
    )
    .unwrap();
    fs::write(
        &i18n_path,
        r##"{"fallback_locale":"en","locales":{"en":{"hero.title":"Updated"},"zh-CN":{"hero.title":"热刷新标题"}}}"##,
    )
    .unwrap();
    let png_v2 = sample_png(b"v2-larger-image");
    let svg_v2 = r#"<svg viewBox="0 0 24 24"><circle r="8"/></svg>"#;
    fs::write(&png_path, &png_v2).unwrap();
    fs::write(&svg_path, svg_v2).unwrap();

    let started = Instant::now();
    let summary = reloader.poll_once();
    rt.update();
    let elapsed = started.elapsed();

    assert!(
        elapsed <= Duration::from_millis(50),
        "Level 1 asset hot reload exceeded 50ms budget: {elapsed:?}"
    );
    assert!(summary.theme_updated);
    assert!(summary.i18n_updated);
    assert_eq!(summary.updated_assets.len(), 2);
    assert!(summary.errors.is_empty());

    let expected_v2_assets = format!("badge={}:icon={}", png_v2.len(), svg_v2.len());
    let refreshed_tree = format!("{:?}", rt.widget_tree().unwrap());
    assert!(refreshed_tree.contains("accent=#F97316"));
    assert!(refreshed_tree.contains("i18n=热刷新标题"));
    assert!(refreshed_tree.contains(&expected_v2_assets));
    assert_eq!(
        mounts.get(),
        1,
        "Level 1 reload must refresh reactively without remounting or restarting"
    );
    assert_eq!(unmounts.get(), 0);

    // Malformed theme/i18n/image inputs isolate errors and preserve last-known-good signals.
    fs::write(&token_path, "{ broken json !!!").unwrap();
    fs::write(&i18n_path, "{ \"locales\": 123 }").unwrap();
    fs::write(&png_path, b"corrupt-png").unwrap();

    let bad = reloader.poll_once();
    rt.update();
    assert_eq!(bad.errors.len(), 3);
    assert_eq!(
        reloader.theme_signal().get().accent_primary,
        Color::rgb(0xF9, 0x73, 0x16)
    );
    let preserved_tree = format!("{:?}", rt.widget_tree().unwrap());
    assert!(preserved_tree.contains("accent=#F97316"));
    assert!(preserved_tree.contains("i18n=热刷新标题"));
    assert!(preserved_tree.contains(&expected_v2_assets));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn action_log_state_preserving_restart_restores_revision_route_scroll_and_draft() {
    let dir = temp_dir("restart-ok");
    let snap_path = dir.join("dev-reload-state.json");

    let mut before_restart = mount_todo_kernel().unwrap();
    before_restart
        .dispatch(ActionRequest::new(
            Actor::human("dev"),
            "todo.add",
            json!({ "title": "Verify Action Log replay" }),
        ))
        .unwrap();
    before_restart
        .dispatch(ActionRequest::new(
            Actor::human("dev"),
            "todo.add",
            json!({ "title": "Keep scroll and draft intact" }),
        ))
        .unwrap();
    let rev_before = before_restart.revision().value();
    assert_eq!(rev_before, 2);

    let ui_before = TransientUiState {
        active_route: "settings/notifications".into(),
        scroll_offset_y: 418.25,
        draft_text: "未提交的输入草稿".into(),
    };
    let snapshot =
        RestartSnapshot::capture_from_kernel(&before_restart, ui_before.clone()).unwrap();
    snapshot.save_atomic(&snap_path).unwrap();

    // Simulate incremental Rust rebuild + fresh process startup restoring from snapshot.
    let (after_restart, outcome) =
        RestartSnapshot::restore_or_cold_fallback(&snap_path, mount_todo_kernel).unwrap();
    assert_eq!(after_restart.revision().value(), rev_before);
    assert_eq!(
        outcome,
        RestartRestoreOutcome::Restored {
            replayed_actions: 2,
            kernel_revision: rev_before,
            ui: ui_before,
        }
    );

    let tree_json = serde_json::to_string(after_restart.semantic_tree()).unwrap();
    assert!(tree_json.contains("Verify Action Log replay"));
    assert!(tree_json.contains("Keep scroll and draft intact"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn action_schema_change_emits_diagnostic_and_cold_falls_back_cleanly_with_one_click_reset() {
    let dir = temp_dir("restart-fallback");
    let snap_path = dir.join("dev-reload-state.json");

    // Step 1: First action is valid (`todo.add`), second action simulates a dev schema rename
    // (`label` instead of required `title`). Replay must NOT leave partial mutation from step 0.
    let incompatible_snap = RestartSnapshot {
        schema_version: 1,
        kernel_revision: 2,
        active_route: "archive".into(),
        scroll_offset_y: 120.0,
        draft_text: "stale draft".into(),
        action_log_tail: vec![
            RecordedAction::new("todo.add", json!({ "title": "Should be discarded" })),
            RecordedAction::new(
                "todo.add",
                json!({ "label": "Renamed param breaks schema" }),
            ),
        ],
    };
    incompatible_snap.save_atomic(&snap_path).unwrap();

    let (fallback_kernel, outcome) =
        RestartSnapshot::restore_or_cold_fallback(&snap_path, mount_todo_kernel).unwrap();

    assert_eq!(
        fallback_kernel.revision().value(),
        0,
        "partial mutations from earlier steps must be discarded on schema mismatch cold fallback"
    );
    let tree_json = serde_json::to_string(fallback_kernel.semantic_tree()).unwrap();
    assert!(!tree_json.contains("Should be discarded"));
    assert!(
        !snap_path.exists(),
        "broken snapshot should be cleared so subsequent boots start clean"
    );

    match outcome {
        RestartRestoreOutcome::ColdFallback {
            failed_action,
            diagnostic,
            ui,
            ..
        } => {
            assert_eq!(failed_action.as_deref(), Some("todo.add"));
            assert!(diagnostic.contains("warning[dev_reload_cold_fallback]"));
            assert!(diagnostic.contains("todo.add"));
            assert_eq!(ui, TransientUiState::default());
        }
        other => panic!("expected ColdFallback, got {other:?}"),
    }

    // Step 2: Persist a valid session then invoke one-click cold reset.
    let mut live_kernel = mount_todo_kernel().unwrap();
    live_kernel
        .dispatch(ActionRequest::new(
            Actor::human("dev"),
            "todo.add",
            json!({ "title": "Before one-click cold reset" }),
        ))
        .unwrap();
    RestartSnapshot::capture_from_kernel(
        &live_kernel,
        TransientUiState {
            active_route: "detail/42".into(),
            scroll_offset_y: 88.0,
            draft_text: "draft to wipe".into(),
        },
    )
    .unwrap()
    .save_atomic(&snap_path)
    .unwrap();
    assert!(snap_path.exists());

    let (reset_kernel, reset_ui) =
        RestartSnapshot::cold_reset(&snap_path, mount_todo_kernel).unwrap();
    assert!(!snap_path.exists());
    assert_eq!(reset_kernel.revision().value(), 0);
    assert_eq!(reset_ui, TransientUiState::default());

    let _ = fs::remove_dir_all(&dir);
}
