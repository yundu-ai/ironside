use ironside_core::agent::{
    ActionError, ActionLogOutcome, ActionRisk, Actor, ActorKind, ActorSelector, CapabilityPolicy,
    CapabilityRule, DispatchOutcome, Revision, SubtreeQuery,
};
use ironside_core::semantic::{NativeIslandData, SemanticKey, SemanticRole};
use ironside_kernel::{AgentKernel, KernelConfig};
use ironside_plugins::api::{
    ExtensionPointDefinition, ExtensionPointId, HostServices, PluginContext, PluginLifecycle,
};
use ironside_plugins::manifest::{Contribution, PluginInfo, PluginManifest, RuntimeType};
use ironside_plugins::runtime::{PluginRuntime, PluginState};
use ironside_ui::KernelPluginBridge;
use ironside_ui::todo_app::TodoKernelApp;
use serde_json::json;

mod part_1;
mod part_2;

fn todo_plugin_policy(plugin_id: &str) -> CapabilityPolicy {
    let plugin = ActorSelector::Exact {
        kind: ActorKind::Plugin,
        id: plugin_id.to_string(),
    };
    CapabilityPolicy::human_and_system_default()
        .with_rule(CapabilityRule::allow(plugin.clone()).with_action_pattern("semantic.read"))
        .with_rule(CapabilityRule::allow(plugin.clone()).with_action_pattern("extension.register"))
        .with_rule(CapabilityRule::allow(plugin.clone()).with_action_pattern("island.declare"))
        .with_rule(
            CapabilityRule::allow(plugin.clone())
                .with_action_pattern("todo.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(plugin)
                .with_action_pattern("todo.*")
                .with_min_risk(ActionRisk::Destructive),
        )
}

struct TodoStaticPlugin;

impl PluginLifecycle for TodoStaticPlugin {
    fn on_init(
        &mut self,
        context: &PluginContext,
        host: &mut HostServices<'_>,
    ) -> Result<(), String> {
        if context.actor != Actor::plugin("org.ironside.todo-static") {
            return Err("unexpected plugin actor identity".to_string());
        }
        let summary = host.observe_summary().map_err(|err| err.to_string())?;
        if summary.revision != Revision::initial() || summary.total_nodes != 17 {
            return Err(format!(
                "unexpected initial summary: rev={} total_nodes={}",
                summary.revision, summary.total_nodes
            ));
        }

        let list_key = SemanticKey::new("todo/list").map_err(|err| err.to_string())?;
        let list_node = host
            .query_node(&list_key)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "missing `todo/list` node".to_string())?;
        if list_node.children.len() != 2 {
            return Err(format!(
                "expected 2 sample todo items, got {}",
                list_node.children.len()
            ));
        }

        let subtree = host
            .query_subtree(&SubtreeQuery {
                root_key: Some(list_key),
                roles: Some(vec![SemanticRole::ListItem]),
                offset: 0,
                limit: Some(10),
            })
            .map_err(|err| err.to_string())?;
        if subtree.total_matched != 2 {
            return Err(format!(
                "expected 2 list items in subtree, got {}",
                subtree.total_matched
            ));
        }
        Ok(())
    }

    fn on_activate(&mut self, host: &mut HostServices<'_>) -> Result<(), String> {
        let outcome = host
            .dispatch_action(
                "todo.add",
                None,
                json!({ "title": "静态插件添加待办" }),
                Some(Revision::initial()),
            )
            .map_err(|err| err.to_string())?;
        match outcome {
            DispatchOutcome::Applied(applied) => {
                if applied.revision != Revision::new(1) || applied.output["id"] != json!(3) {
                    return Err(format!("unexpected todo.add outcome: {applied:?}"));
                }
            }
            DispatchOutcome::PendingApproval(pending) => {
                return Err(format!("unexpected pending approval: {}", pending.id));
            }
        }

        host.register_contribution(
            ExtensionPointId::new("app.command"),
            json!({ "cmd": "todo.static.quick_add" }),
        )
        .map_err(|err| err.to_string())?;

        let island_key =
            SemanticKey::new("todo/plugins/static-panel").map_err(|err| err.to_string())?;
        host.declare_native_island(
            island_key,
            NativeIslandData {
                host_kind: "panel".to_string(),
                provider_plugin_id: Some("spoofed-plugin".to_string()),
                title: Some("Static Todo Panel".to_string()),
                interactive: true,
            },
        )
        .map_err(|err| err.to_string())?;
        Ok(())
    }
}
