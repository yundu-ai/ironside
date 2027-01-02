use ironside::prelude::*;
use serde_json::{Value, json};

struct CounterApp {
    count: Signal<usize>,
}

impl Component for CounterApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>"Increment"</PrimaryButton>
                </Row>
                <Text muted>"Single-crate Ironside desktop starter"</Text>
            </Col>
        }
    }
}

struct TaskKernelApp {
    items: Vec<String>,
}

impl KernelApp for TaskKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.e2e.tasks", "E2E Tasks", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "tasks.add",
            "Add Task",
            "Appends a new task item",
            ActionRisk::Write,
            json!({ "type": "object", "required": ["title"] }),
        )]
    }

    fn validate_params(&self, req: &ActionRequest) -> Result<(), ActionError> {
        if req
            .params
            .get("title")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
        {
            Ok(())
        } else {
            Err(ActionError::InvalidParams {
                reason: "non-empty `title` required".to_string(),
            })
        }
    }

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
        let title = req.params["title"].as_str().unwrap_or_default().to_string();
        self.items.push(title);
        Ok(json!({ "count": self.items.len() }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("tasks")?, SemanticRole::Document)
                .with_label("Tasks")
                .with_action(ActionBinding::new("tasks.add")),
        )?;
        for (i, item) in self.items.iter().enumerate() {
            b.add_child(
                root,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("tasks/item_{i}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(item.clone()),
            )?;
        }
        b.build()
    }
}

#[test]
fn counter_app_runs_headless_verification_and_updates_on_click() {
    let report = AppBuilder::new("Ironside Counter")
        .size(420, 180)
        .run_headless(CounterApp { count: signal(0) })
        .expect("first-frame headless verification");
    assert_eq!(report.title, "Ironside Counter");
    assert_eq!((report.width, report.height), (420, 180));
    assert!(report.draw_calls > 0);
    assert!(report.accesskit_nodes >= 3);

    let mut session = IronsideApp::new("Counter", CounterApp { count: signal(0) })
        .size(420, 180)
        .into_session();
    assert!(session.contains_text("Count: 0"));
    assert!(session.click_text("Increment"));
    assert!(session.contains_text("Count: 1"));
}

#[test]
fn fluent_button_and_text_input_helpers_work_in_single_entry_prelude() {
    struct FormView {
        editor: Signal<TextEditor>,
        clicks: Signal<usize>,
    }

    impl Component for FormView {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let clicks = self.clicks;
            col([
                text(format!("Clicks: {}", clicks.get())).title_md(),
                text_input(self.editor),
                button("Save", clicks.updater(|n| *n += 1)),
            ])
            .surface()
            .p(16.0)
            .gap(8.0)
        }
    }

    let mut session = DesktopSession::new(
        FormView {
            editor: signal(TextEditor::new()),
            clicks: signal(0),
        },
        480,
        240,
    );
    assert!(session.contains_text("Clicks: 0"));
    assert!(session.click_text("Save"));
    assert!(session.contains_text("Clicks: 1"));
}

#[test]
fn headless_session_enforces_default_deny_and_dispatches_authorized_actions() {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Human,
        })
        .with_action_pattern("tasks.*"),
    );
    let mut session = HeadlessSession::mount_with_config(
        TaskKernelApp { items: Vec::new() },
        KernelConfig {
            policy,
            ..KernelConfig::default()
        },
    )
    .expect("mount headless session");

    let denied = session.dispatch_agent("bot-1", "tasks.add", json!({ "title": "blocked" }));
    assert!(
        denied.is_err(),
        "Default-Deny policy must block unauthorized agent"
    );

    let outcome = session
        .dispatch_human(
            "alice",
            "tasks.add",
            json!({ "title": "Ship single-crate facade" }),
        )
        .expect("authorized human dispatch");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    assert_eq!(session.revision(), Revision::new(1));
    assert_eq!(session.semantic_tree().len(), 2);

    let ndjson = session.export_action_log_ndjson().expect("export ndjson");
    assert!(ndjson.contains("tasks.add"));
}

#[cfg(feature = "desktop")]
#[test]
fn kernel_surface_exports_stable_semantic_keys_through_default_accesskit() {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Human,
        })
        .with_action_pattern("tasks.*"),
    );
    let kernel = AgentKernel::mount_with_config(
        TaskKernelApp {
            items: vec!["Verify default AccessKit".to_string()],
        },
        KernelConfig {
            policy,
            ..KernelConfig::default()
        },
    )
    .expect("mount kernel");
    let handle = KernelHandle::spawn(kernel);
    let (surface, sync) = KernelSurface::attach(
        handle,
        Actor::human("local-user"),
        SemanticRenderMetrics::desktop(),
        ViewOverrideRegistry::new(),
    );

    let mut session = AppBuilder::new("Kernel Window")
        .size(640, 420)
        .with_kernel_sync(sync)
        .build_session(surface);
    let ak = session
        .export_accesskit_update(true)
        .expect("default AccessKit tree for KernelSurface");
    assert!(
        ak.nodes
            .iter()
            .any(|(_, node)| node.author_id() == Some("tasks/item_0")),
        "AccessKit tree must preserve stable SemanticKey author_id"
    );
}
