use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::i18n::LocaleId;
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::Color;
use ironside_core::theme::ThemeTokens;
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

use super::assets::{AssetHotReloader, AssetKind};
use super::parsers::{AssetPayload, parse_i18n_json, parse_theme_tokens_json};
use super::restart::{
    RESTART_SNAPSHOT_SCHEMA_VERSION, RecordedAction, RestartRestoreOutcome, RestartSnapshot,
    TransientUiState,
};
use super::watcher::{FilePollWatcher, MAX_POLL_INTERVAL_BUDGET};

fn temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ironside-hot-reload-unit-{}-{tag}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[derive(Default)]
struct MiniCounterApp {
    count: i64,
    notes: Vec<String>,
}

impl KernelApp for MiniCounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("mini.counter", "Mini Counter", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "counter.add",
                "Add Delta",
                "Add integer delta to counter",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["delta"] }),
            ),
            ActionDescriptor::new(
                "counter.note",
                "Append Note",
                "Append note text",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["text"] }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "counter.add" => {
                let delta = request
                    .params
                    .get("delta")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "counter.add requires integer parameter `delta`".to_string(),
                    })?;
                self.count += delta;
                Ok(json!({ "count": self.count }))
            }
            "counter.note" => {
                let text = request
                    .params
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "counter.note requires string parameter `text`".to_string(),
                    })?;
                self.notes.push(text.to_string());
                Ok(json!({ "notes": self.notes.len() }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("app/counter")?, SemanticRole::Region)
                .with_label(format!("count={}", self.count))
                .with_value(format!("{}:{}", self.count, self.notes.join(","))),
        )?;
        b.build()
    }
}

fn mount_mini_kernel() -> Result<AgentKernel<MiniCounterApp>, String> {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Human,
        })
        .with_action_pattern("counter.*"),
    );
    AgentKernel::mount_with_config(
        MiniCounterApp::default(),
        KernelConfig {
            policy,
            ..KernelConfig::default()
        },
    )
    .map_err(|e| e.to_string())
}

#[test]
fn theme_json_parser_supports_hex_rgba_base_and_rejects_unknown_fields() {
    let raw = r##"{
        "base": "light",
        "accent_primary": "#10b981",
        "surface_canvas": [12, 34, 56],
        "border_focus": { "r": 255, "g": 128, "b": 0, "a": 200 }
    }"##
    .as_bytes();
    let tokens = parse_theme_tokens_json(raw, ThemeTokens::dark()).expect("valid theme JSON");
    assert_eq!(tokens.accent_primary, Color::rgb(0x10, 0xb9, 0x81));
    assert_eq!(tokens.surface_canvas, Color::rgb(12, 34, 56));
    assert_eq!(tokens.border_focus, Color::rgba(255, 128, 0, 200));
    assert_eq!(tokens.text_primary, ThemeTokens::light().text_primary);

    let bad_field = r##"{ "nonexistent_token": "#ffffff" }"##.as_bytes();
    assert!(parse_theme_tokens_json(bad_field, ThemeTokens::dark()).is_err());

    let bad_hex = r##"{ "accent_primary": "#zzzzzz" }"##.as_bytes();
    assert!(parse_theme_tokens_json(bad_hex, ThemeTokens::dark()).is_err());
}

#[test]
fn i18n_json_parser_handles_bundle_catalog_flat_and_rejects_malformed() {
    let bundle_json = r##"{
        "fallback_locale": "en",
        "locales": {
            "en": {
                "title": "Workspace",
                "items": { "one": "1 item", "other": "{count} items" }
            },
            "zh-CN": {
                "title": "工作区"
            }
        }
    }"##
    .as_bytes();
    let bundle = parse_i18n_json(bundle_json, None).expect("parse multi-locale bundle");
    assert_eq!(bundle.t(&LocaleId::new("zh-CN"), "title"), "工作区");
    assert_eq!(bundle.t_plural(&LocaleId::new("en"), "items", 1), "1 item");
    assert_eq!(
        bundle.t_plural(&LocaleId::new("zh-CN"), "items", 3),
        "3 items"
    );

    let flat = br#"{ "hello": "Bonjour" }"#;
    let fr = parse_i18n_json(flat, Some(&LocaleId::new("fr"))).expect("parse flat");
    assert_eq!(fr.t(&LocaleId::new("fr"), "hello"), "Bonjour");

    let broken = br#"{ "hello": 12345 }"#;
    assert!(parse_i18n_json(broken, Some(&LocaleId::new("en"))).is_err());
}

#[test]
fn asset_hot_reloader_isolates_corrupted_svg_and_png_while_keeping_last_good() {
    let dir = temp_dir("assets");
    let icon_path = dir.join("logo.svg");
    let img_path = dir.join("badge.png");

    fs::write(&icon_path, "<svg viewBox=\"0 0 16 16\"></svg>").unwrap();
    let mut valid_png = b"\x89PNG\r\n\x1a\n".to_vec();
    valid_png.extend_from_slice(&[0u8; 20]);
    fs::write(&img_path, &valid_png).unwrap();

    let mut reloader = AssetHotReloader::new()
        .with_sync_global_theme(false)
        .with_poll_interval(Duration::from_millis(200));
    assert_eq!(reloader.poll_interval(), MAX_POLL_INTERVAL_BUDGET);

    reloader.watch_asset_file("logo", &icon_path).unwrap();
    reloader.watch_asset_file("badge", &img_path).unwrap();
    assert_eq!(reloader.assets_signal().get().len(), 2);

    fs::write(&icon_path, "<svg broken without close").unwrap();
    fs::write(&img_path, b"not-a-png").unwrap();
    let summary = reloader.poll_once();
    assert_eq!(summary.errors.len(), 2);
    assert!(summary.updated_assets.is_empty());
    assert_eq!(summary.errors[0].kind, AssetKind::VectorOrImage);
    assert!(reloader.last_error_signal().get().is_some());

    let snapshot = reloader.assets_signal().get();
    assert!(matches!(
        snapshot.get("logo").map(|e| &e.payload),
        Some(AssetPayload::Svg(s)) if s.contains("0 0 16 16")
    ));
    assert!(matches!(
        snapshot.get("badge").map(|e| &e.payload),
        Some(AssetPayload::Raster {
            mime: "image/png",
            ..
        })
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn background_file_poll_watcher_detects_write_within_budget() {
    let dir = temp_dir("watcher");
    let token_path = dir.join("tokens.json");
    fs::write(&token_path, r##"{ "accent_primary": "#112233" }"##).unwrap();

    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let watcher = FilePollWatcher::spawn(
        vec![token_path.clone()],
        Duration::from_millis(10),
        move || {
            hits_clone.fetch_add(1, Ordering::SeqCst);
        },
    );

    std::thread::sleep(Duration::from_millis(15));
    fs::write(&token_path, r##"{ "accent_primary": "#445566" }"##).unwrap();
    let deadline = Instant::now() + Duration::from_millis(250);
    while hits.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    watcher.stop();
    assert!(
        hits.load(Ordering::SeqCst) >= 1,
        "watcher must fire wake callback on file change"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn restart_snapshot_captures_replays_falls_back_on_schema_change_and_cold_resets() {
    let dir = temp_dir("restart");
    let snap_path = dir.join("dev-reload-state.json");

    // 1. Capture live Action Log + transient UI state and replay cleanly across restart.
    let mut kernel = mount_mini_kernel().unwrap();
    kernel
        .dispatch(ActionRequest::new(
            Actor::human("dev"),
            "counter.add",
            json!({ "delta": 5 }),
        ))
        .unwrap();
    kernel
        .dispatch(ActionRequest::new(
            Actor::human("dev"),
            "counter.note",
            json!({ "text": "keep across restart" }),
        ))
        .unwrap();
    let ui = TransientUiState {
        active_route: "history".into(),
        scroll_offset_y: 240.5,
        draft_text: "unsent draft".into(),
    };
    let captured = RestartSnapshot::capture_from_kernel(&kernel, ui.clone()).unwrap();
    assert_eq!(captured.schema_version, RESTART_SNAPSHOT_SCHEMA_VERSION);
    assert_eq!(captured.kernel_revision, 2);
    assert_eq!(captured.action_log_tail.len(), 2);
    captured.save_atomic(&snap_path).unwrap();

    let (restored_kernel, outcome) =
        RestartSnapshot::restore_or_cold_fallback(&snap_path, mount_mini_kernel).unwrap();
    assert_eq!(restored_kernel.revision().value(), 2);
    assert_eq!(restored_kernel.app().count, 5);
    assert_eq!(restored_kernel.app().notes, vec!["keep across restart"]);
    assert_eq!(
        outcome,
        RestartRestoreOutcome::Restored {
            replayed_actions: 2,
            kernel_revision: 2,
            ui,
        }
    );

    // 2. Mid-replay Action parameter schema change discards partial replay and falls back cleanly.
    let incompatible = RestartSnapshot {
        action_log_tail: vec![
            RecordedAction::new("counter.add", json!({ "delta": 10 })),
            RecordedAction::new("counter.note", json!({ "renamed_body": "v2 schema" })),
        ],
        ..captured
    };
    incompatible.save_atomic(&snap_path).unwrap();

    let (clean_kernel, fallback) =
        RestartSnapshot::restore_or_cold_fallback(&snap_path, mount_mini_kernel).unwrap();
    assert_eq!(clean_kernel.revision().value(), 0);
    assert_eq!(clean_kernel.app().count, 0);
    assert!(clean_kernel.app().notes.is_empty());
    assert!(!snap_path.exists(), "incompatible snapshot must be cleared");
    assert!(matches!(
        fallback,
        RestartRestoreOutcome::ColdFallback {
            failed_action: Some(ref act),
            ref diagnostic,
            ..
        } if act == "counter.note" && diagnostic.contains("counter.note")
    ));

    // 3. Unsupported schema_version falls back cleanly without failing startup.
    fs::write(&snap_path, r#"{ "schema_version": 99 }"#).unwrap();
    let (clean_after_ver, ver_fallback) =
        RestartSnapshot::restore_or_cold_fallback(&snap_path, mount_mini_kernel).unwrap();
    assert_eq!(clean_after_ver.revision().value(), 0);
    assert!(matches!(
        ver_fallback,
        RestartRestoreOutcome::ColdFallback {
            failed_action: None,
            ..
        }
    ));

    // 4. One-click cold reset removes snapshot and returns clean state.
    RestartSnapshot::capture_from_kernel(&restored_kernel, TransientUiState::default())
        .unwrap()
        .save_atomic(&snap_path)
        .unwrap();
    assert!(snap_path.exists());
    let (reset_kernel, reset_ui) =
        RestartSnapshot::cold_reset(&snap_path, mount_mini_kernel).unwrap();
    assert!(!snap_path.exists());
    assert_eq!(reset_kernel.revision().value(), 0);
    assert_eq!(reset_ui, TransientUiState::default());

    let _ = fs::remove_dir_all(&dir);
}
