//! Official six-platform single-crate `Platform Slice` starter template
//! (`is new <name> --template six-platform`, ADR-0043, ADR-0052).

mod harmonyos;
mod slices;

pub(crate) fn render_six_platform_files(crate_name: &str) -> Vec<(String, String)> {
    let ver = env!("CARGO_PKG_VERSION");
    let cargo_toml = format!(
        r#"[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2024"

# Shared zero-platform-SDK dependencies only (ADR-0043 Platform Slice).
[dependencies]
ironside = {{ version = "{ver}", default-features = false, features = ["bitmap"] }}
serde_json = "1.0"

# Platform-exclusive dependencies (zero cross-platform bleed across the 6 targets).
[target.'cfg(target_os = "ios")'.dependencies]
# Add iOS-only native SDK crates here (excluded from Android/HarmonyOS/Desktop).

[target.'cfg(target_os = "android")'.dependencies]
# Add Android-only native SDK crates here.

[target.'cfg(target_env = "ohos")'.dependencies]
# Add HarmonyOS-only native SDK crates here.

[target.'cfg(target_os = "macos")'.dependencies]
ironside = {{ version = "{ver}", default-features = false, features = ["desktop", "bitmap"] }}

[target.'cfg(target_os = "windows")'.dependencies]
ironside = {{ version = "{ver}", default-features = false, features = ["desktop", "bitmap"] }}

[target.'cfg(all(target_os = "linux", not(target_env = "ohos")))'.dependencies]
ironside = {{ version = "{ver}", default-features = false, features = ["desktop", "bitmap"] }}
"#
    );

    let app_mod = r#"//! Shared business core (zero OS SDK dependencies, ADR-0043).

pub mod state;
pub mod view;

pub use state::{AppKernelState, mount_app_kernel};
pub use view::AppView;
"#
    .to_string();

    let app_state = format!(
        r#"//! Pure shared `KernelApp` state machine governed by `AgentKernel` (zero OS SDK imports).

use ironside::prelude::*;
use serde_json::{{Value, json}};

/// Cross-platform business state shared identically across all 6 native targets.
pub struct AppKernelState {{
    pub title: String,
    pub items: Vec<String>,
}}

impl AppKernelState {{
    pub fn new(title: impl Into<String>) -> Self {{
        Self {{
            title: title.into(),
            items: vec!["Verify six-platform slice isolation".to_string()],
        }}
    }}
}}

impl KernelApp for AppKernelState {{
    fn metadata(&self) -> KernelAppMetadata {{
        KernelAppMetadata::new("{crate_name}.app", "{crate_name}", "0.1.0")
    }}

    fn actions(&self) -> Vec<ActionDescriptor> {{
        vec![ActionDescriptor::new(
            "items.add",
            "Add Item",
            "Appends a shared item across all platforms",
            ActionRisk::Write,
            json!({{ "type": "object", "required": ["label"] }}),
        )]
    }}

    fn validate_params(&self, req: &ActionRequest) -> Result<(), ActionError> {{
        let valid = req
            .params
            .get("label")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if valid {{
            Ok(())
        }} else {{
            Err(ActionError::InvalidParams {{
                reason: "non-empty `label` required".to_string(),
            }})
        }}
    }}

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {{
        let label = req.params["label"].as_str().unwrap_or_default().to_string();
        self.items.push(label);
        Ok(json!({{ "count": self.items.len() }}))
    }}

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {{
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("app")?, SemanticRole::Document)
                .with_label(self.title.clone())
                .with_action(ActionBinding::new("items.add")),
        )?;
        for (idx, item) in self.items.iter().enumerate() {{
            b.add_child(
                root,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("app/item_{{idx}}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(item.clone()),
            )?;
        }}
        b.build()
    }}
}}

/// Mounts the shared `AppKernelState` under a Default-Deny `CapabilityPolicy`.
pub fn mount_app_kernel(title: impl Into<String>) -> HeadlessSession<AppKernelState> {{
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {{
            kind: ActorKind::Human,
        }})
        .with_action_pattern("items.*"),
    );
    HeadlessSession::mount_with_config(
        AppKernelState::new(title),
        KernelConfig {{
            policy,
            ..KernelConfig::default()
        }},
    )
    .expect("mount six-platform kernel")
}}
"#
    );

    let app_view =
        r#"//! Declarative cross-platform `rsx!` page (zero compile-time OS SDK imports).
//!
//! Pure visual / navigation layout differences read runtime `TargetPlatform`
//! so `is dev --qr` on macOS/Linux/Windows renders 1:1 mobile layouts live (ADR-0042).

use ironside::prelude::*;

pub struct AppView {
    pub title: String,
    pub count: Signal<usize>,
}

impl AppView {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            count: signal(0),
        }
    }
}

impl Component for AppView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count;
        let layout_target = current_target_platform();
        let nav_hint = match layout_target {
            TargetPlatform::Ios => "Navigation: Native iOS bottom TabBar",
            TargetPlatform::Android | TargetPlatform::HarmonyOS => {
                "Navigation: Mobile adaptive bottom bar"
            }
            _ => "Navigation: Desktop sidebar / top chrome",
        };
        let title = self.title.clone();
        let target_label = layout_target.as_str().to_string();

        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>{title} " · Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>"Increment"</PrimaryButton>
                </Row>
                <Text muted>"Runtime layout target: " {target_label}</Text>
                <Text muted>{nav_hint}</Text>
            </Col>
        }
    }
}
"#
        .to_string();

    let main_rs = format!(
        r#"mod app;
mod platform;
#[cfg(test)]
mod tests;

use serde_json::json;

fn main() {{
    let mut kernel = app::mount_app_kernel("{crate_name}");
    let _ = kernel.dispatch_human(
        "local-user",
        "items.add",
        json!({{ "label": format!("Booted on {{}}", platform::active_slice_name()) }}),
    );
    println!(
        "Ironside six-platform slice ready (slice={{}}, rev={{}}, nodes={{}})",
        platform::active_slice_name(),
        kernel.revision().value(),
        kernel.semantic_tree().len(),
    );
    let view = app::AppView::new("{crate_name}");
    platform::launch_app("{crate_name}", view).expect("launch six-platform view");
}}
"#
    );

    let tests_rs = format!(
        r#"use ironside::prelude::*;
use serde_json::json;

use crate::{{app, platform}};

#[test]
fn six_platform_mounts_shared_view_and_updates_on_click() {{
    let mut kernel = app::mount_app_kernel("{crate_name}");
    let outcome = kernel
        .dispatch_human("local-user", "items.add", json!({{ "label": "Checked" }}))
        .expect("dispatch items.add");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    assert_eq!(kernel.revision(), Revision::new(1));

    let (w, h) = platform::active_slice().default_viewport;
    let mut session = DesktopSession::new(app::AppView::new("{crate_name}"), w, h);
    assert!(session.contains_text("Count: 0"));

    #[cfg(any(
        target_os = "macos",
        target_os = "windows",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    {{
        let ak = session
            .export_accesskit_update(true)
            .expect("desktop slice exports AccessKit tree by default");
        assert!(ak.nodes.len() >= 3);
    }}

    assert!(session.click_text("Increment"));
    assert!(session.contains_text("Count: 1"));
}}
"#
    );

    let mut files = vec![
        ("Cargo.toml".to_string(), cargo_toml),
        ("src/main.rs".to_string(), main_rs),
        ("src/tests.rs".to_string(), tests_rs),
        ("src/app/mod.rs".to_string(), app_mod),
        ("src/app/state.rs".to_string(), app_state),
        ("src/app/view.rs".to_string(), app_view),
    ];
    files.extend(slices::render_platform_slice_files(crate_name));
    files.extend(harmonyos::render_harmonyos_files(crate_name));
    files
}
