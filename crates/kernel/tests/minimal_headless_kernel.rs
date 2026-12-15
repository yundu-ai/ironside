use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticKeyError, SemanticNodeDraft, SemanticRole, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

struct CounterApp {
    count: i64,
}

impl CounterApp {
    fn new(initial: i64) -> Self {
        Self { count: initial }
    }
}

impl KernelApp for CounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("counter.demo", "Counter Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "counter.increment",
            "Increment Counter",
            "Increment the counter by a positive step",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": { "step": { "type": "integer", "minimum": 1 } },
                "required": ["step"],
                "additionalProperties": false
            }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "counter.increment" => {
                let step = request
                    .params
                    .get("step")
                    .and_then(Value::as_i64)
                    .filter(|&v| v >= 1)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "step must be a positive integer".to_string(),
                    })?;
                self.count += step;
                Ok(json!({ "count": self.count }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut builder = SemanticTreeBuilder::new();
        let root = builder.set_root(
            SemanticNodeDraft::new(SemanticKey::new("counter.app")?, SemanticRole::Document)
                .with_label("Counter Demo"),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter.app/value")?, SemanticRole::Status)
                .with_label("Current Value")
                .with_value(self.count.to_string()),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("counter.app/increment")?,
                SemanticRole::Button,
            )
            .with_label("Add One")
            .with_action(
                ActionBinding::new("counter.increment")
                    .with_trigger("press")
                    .with_default_params(json!({ "step": 1 })),
            ),
        )?;
        builder.build()
    }
}

#[test]
fn rejects_invalid_and_duplicate_semantic_keys() {
    assert_eq!(SemanticKey::new(""), Err(SemanticKeyError::Empty));
    assert!(matches!(
        SemanticKey::new("/leading"),
        Err(SemanticKeyError::LeadingOrTrailingSlash(_))
    ));
    assert!(matches!(
        SemanticKey::new("trailing/"),
        Err(SemanticKeyError::LeadingOrTrailingSlash(_))
    ));
    assert!(matches!(
        SemanticKey::new("a//b"),
        Err(SemanticKeyError::EmptySegment(_))
    ));
    assert!(matches!(
        SemanticKey::new("a/../b"),
        Err(SemanticKeyError::ReservedSegment(_))
    ));
    assert!(matches!(
        SemanticKey::new("todo/bad key"),
        Err(SemanticKeyError::InvalidCharacter { ch: ' ', .. })
    ));

    let mut builder = SemanticTreeBuilder::new();
    let root = builder
        .set_root(SemanticNodeDraft::new(
            SemanticKey::new("app").unwrap(),
            SemanticRole::Document,
        ))
        .unwrap();
    builder
        .add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/item").unwrap(), SemanticRole::Text),
        )
        .unwrap();
    let dup = builder.add_child(
        root,
        SemanticNodeDraft::new(SemanticKey::new("app/item").unwrap(), SemanticRole::Text),
    );
    assert_eq!(dup, Err(SemanticTreeError::DuplicateKey("app/item".into())));
}

#[test]
fn mounts_headless_kernel_app_and_advances_revision_on_valid_actions() {
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("counter.*"),
    );
    let mut kernel = AgentKernel::mount_with_config(
        CounterApp::new(10),
        KernelConfig::default().with_policy(policy),
    )
    .expect("mount succeeds");
    assert_eq!(kernel.revision(), Revision::initial());
    assert_eq!(kernel.metadata().id, "counter.demo");

    let value_key = SemanticKey::new("counter.app/value").unwrap();
    let button_key = SemanticKey::new("counter.app/increment").unwrap();
    assert_eq!(
        kernel
            .semantic_tree()
            .get_by_key(&value_key)
            .and_then(|n| n.value.as_deref()),
        Some("10")
    );

    let DispatchOutcome::Applied(outcome) = kernel
        .dispatch(
            ActionRequest::new(
                Actor::agent("assistant-1").with_session("sess-01"),
                "counter.increment",
                json!({ "step": 5 }),
            )
            .with_target(button_key),
        )
        .expect("valid action succeeds")
    else {
        panic!("expected immediate application");
    };

    assert_eq!(outcome.revision, Revision::new(1));
    assert_eq!(outcome.output, json!({ "count": 15 }));
    assert_eq!(kernel.revision(), Revision::new(1));
    assert_eq!(
        kernel
            .semantic_tree()
            .get_by_key(&value_key)
            .and_then(|n| n.value.as_deref()),
        Some("15")
    );
}

#[test]
fn rejects_invalid_actions_without_advancing_revision() {
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("counter.*"),
    );
    let mut kernel = AgentKernel::mount_with_config(
        CounterApp::new(0),
        KernelConfig::default().with_policy(policy),
    )
    .expect("mount succeeds");

    let unknown = kernel.dispatch(ActionRequest::new(
        Actor::human("user-1"),
        "counter.reset",
        json!({}),
    ));
    assert_eq!(
        unknown,
        Err(ActionError::UnknownAction {
            action: "counter.reset".to_string()
        })
    );
    assert_eq!(kernel.revision(), Revision::initial());

    let bad_params = kernel.dispatch(ActionRequest::new(
        Actor::agent("agent-1"),
        "counter.increment",
        json!({ "step": 0 }),
    ));
    assert!(matches!(bad_params, Err(ActionError::InvalidParams { .. })));
    assert_eq!(kernel.revision(), Revision::initial());

    let missing_target = kernel.dispatch(
        ActionRequest::new(
            Actor::agent("agent-1"),
            "counter.increment",
            json!({ "step": 1 }),
        )
        .with_target(SemanticKey::new("counter.app/nonexistent").unwrap()),
    );
    assert_eq!(
        missing_target,
        Err(ActionError::TargetNotFound {
            target: SemanticKey::new("counter.app/nonexistent").unwrap()
        })
    );
    assert_eq!(kernel.revision(), Revision::initial());
}
