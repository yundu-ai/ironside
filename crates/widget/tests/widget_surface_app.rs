use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{
    ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
    Revision,
};
use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticRole};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_reactivity::{Signal, signal};
use ironside_widget::{
    ACTION_PRESS, ACTION_SET_VALUE, WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};
use serde_json::json;

struct CounterForm {
    count: Signal<u64>,
    name: Signal<String>,
}

impl Component for CounterForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Deliberately wrap annotated controls in an unannotated layout container so projection
        // skips the wrapper and attaches children under the root.
        WidgetNode::container(vec![WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", self.count.get())).semantics(
                WidgetSemantics::new(
                    SemanticKey::new("app/counter").unwrap(),
                    SemanticRole::Button,
                )
                .with_label("Increment")
                .with_value(self.count.get().to_string())
                .with_action(ActionBinding::new(ACTION_PRESS)),
            ),
            WidgetNode::text(self.name.get()).semantics(
                WidgetSemantics::new(
                    SemanticKey::new("app/name").unwrap(),
                    SemanticRole::TextInput,
                )
                .with_label("Name")
                .with_value(self.name.get())
                .with_action(ActionBinding::new(ACTION_SET_VALUE)),
            ),
        ])])
    }
}

fn agent_policy() -> CapabilityPolicy {
    CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("widget.*")
        .with_max_risk(ActionRisk::Write),
    )
}

#[test]
fn pure_component_projects_semantic_tree_and_handles_agent_press_and_set_value() {
    let count = signal(0u64);
    let name = signal("initial".to_string());

    let mut runtime = Runtime::new();
    runtime.mount(CounterForm {
        count: count.clone(),
        name: name.clone(),
    });

    let queue = WidgetSurfaceQueue::new();
    let wakeups = Arc::new(AtomicUsize::new(0));
    let wakeups_ref = Arc::clone(&wakeups);
    queue.set_wakeup(move || {
        wakeups_ref.fetch_add(1, Ordering::SeqCst);
    });

    let root_key = SemanticKey::new("app").unwrap();
    let app = WidgetSurfaceApp::new(
        KernelAppMetadata::new("demo.counter", "Counter Form", "0.1.0"),
        root_key.clone(),
        "Counter Form",
        queue.clone(),
    )
    .expect("create surface app");
    let kernel =
        AgentKernel::mount_with_config(app, KernelConfig::default().with_policy(agent_policy()))
            .expect("mount");
    let handle = KernelHandle::local(kernel);
    let mut bridge = WidgetSurfaceBridge::new(handle.clone(), queue, root_key, "Counter Form");

    // Initial projection push uses non-audited action -> Revision 1, ActionLog stays empty.
    assert!(bridge.sync_from_runtime(&runtime).expect("initial sync"));
    assert!(!bridge.sync_from_runtime(&runtime).expect("no-op sync"));
    assert_eq!(handle.snapshot().wait().revision, Revision::new(1));
    assert!(handle.action_log().wait().unwrap().is_empty());

    let snap = handle.snapshot().wait();
    assert_eq!(
        snap.semantic_tree
            .get_by_key(&SemanticKey::new("app/counter").unwrap())
            .and_then(|n| n.value.as_deref()),
        Some("0")
    );

    // Agent submits press and set_value (audited -> logged in ActionLog, wakes UI thread).
    handle
        .dispatch(
            ActionRequest::new(Actor::agent("bot"), ACTION_PRESS, json!({}))
                .with_target(SemanticKey::new("app/counter").unwrap()),
        )
        .wait()
        .expect("agent press");
    handle
        .dispatch(
            ActionRequest::new(
                Actor::agent("bot"),
                ACTION_SET_VALUE,
                json!({ "value": "ironside" }),
            )
            .with_target(SemanticKey::new("app/name").unwrap()),
        )
        .wait()
        .expect("agent set_value");

    assert_eq!(wakeups.load(Ordering::SeqCst), 2);
    assert_eq!(handle.action_log().wait().unwrap().len(), 2);

    // UI thread drains actions, mutates signals, flushes runtime, and re-syncs projection.
    for cmd in bridge.drain_actions() {
        match (
            cmd.action.as_str(),
            cmd.target.as_ref().map(SemanticKey::as_str),
        ) {
            (ACTION_PRESS, Some("app/counter")) => count.set(count.get() + 1),
            (ACTION_SET_VALUE, Some("app/name")) => {
                if let Some(v) = cmd.params.get("value").and_then(|v| v.as_str()) {
                    name.set(v.to_string());
                }
            }
            _ => {}
        }
    }
    runtime.update();
    assert!(
        bridge
            .sync_from_runtime(&runtime)
            .expect("post-action sync")
    );

    let updated = handle.snapshot().wait();
    assert_eq!(
        updated
            .semantic_tree
            .get_by_key(&SemanticKey::new("app/counter").unwrap())
            .and_then(|n| n.value.as_deref()),
        Some("1")
    );
    assert_eq!(
        updated
            .semantic_tree
            .get_by_key(&SemanticKey::new("app/name").unwrap())
            .and_then(|n| n.value.as_deref()),
        Some("ironside")
    );
    // Non-audited sync still did not grow ActionLog beyond the 2 agent actions.
    assert_eq!(handle.action_log().wait().unwrap().len(), 2);
}
