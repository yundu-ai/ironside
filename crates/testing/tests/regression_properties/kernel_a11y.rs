use ironside_core::a11y::{
    A11yProjectionInput, A11ySnapshotDto, AccessibilityTree, IncrementalA11yTracker,
    apply_a11y_update,
};
use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::native_control::{ControlGuardDecision, InputSequenceGuard};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::types::WidgetId;
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use proptest::prelude::*;
use serde_json::{Value, json};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // -----------------------------------------------------------------------
    // 6. AgentKernel Default-Deny & Revision monotonicity across random ops
    // -----------------------------------------------------------------------
    #[test]
    fn prop_agent_kernel_default_deny_and_revision_monotonicity(
        ops in proptest::collection::vec((0u8..4, -50i64..50), 1..40),
    ) {
        struct CounterApp {
            count: i64,
        }
        impl KernelApp for CounterApp {
            fn metadata(&self) -> KernelAppMetadata {
                KernelAppMetadata::new("prop.counter", "Prop Counter", "0.1.0")
            }
            fn actions(&self) -> Vec<ActionDescriptor> {
                vec![
                    ActionDescriptor::new("add", "Add", "Add delta", ActionRisk::Write, json!({})),
                    ActionDescriptor::new("peek", "Peek", "Read count", ActionRisk::Read, json!({}))
                        .with_audit(false),
                ]
            }
            fn validate_params(&self, _: &ActionRequest) -> Result<(), ActionError> {
                Ok(())
            }
            fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
                match req.action.as_str() {
                    "add" => {
                        let d = req.params.get("d").and_then(Value::as_i64).unwrap_or(1);
                        self.count += d;
                        Ok(json!({ "count": self.count }))
                    }
                    "peek" => Ok(json!({ "count": self.count })),
                    other => Err(ActionError::UnknownAction {
                        action: other.to_string(),
                    }),
                }
            }
            fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
                let mut b = SemanticTreeBuilder::new();
                let root = b.set_root(
                    SemanticNodeDraft::new(
                        SemanticKey::new("counter/root")?,
                        SemanticRole::Document,
                    )
                    .with_value(self.count.to_string())
                    .with_action(ActionBinding::new("add")),
                )?;
                let _ = root;
                b.build()
            }
        }

        let mut policy = CapabilityPolicy::default_deny();
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Agent,
                id: "trusted-agent".to_string(),
            })
            .with_action_pattern("add"),
        );
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ActorKind::Agent,
                id: "trusted-agent".to_string(),
            })
            .with_action_pattern("peek"),
        );
        let mut kernel = AgentKernel::mount_with_config(
            CounterApp { count: 0 },
            KernelConfig {
                policy,
                ..KernelConfig::default()
            },
        )
        .expect("mount");

        let trusted = Actor::agent("trusted-agent");
        let untrusted = Actor::agent("rogue-agent");
        let mut last_rev = kernel.revision().value();

        for (kind, delta) in ops {
            match kind {
                0 => {
                    let res = kernel.dispatch(ActionRequest::new(
                        untrusted.clone(),
                        "add",
                        json!({ "d": delta }),
                    ));
                    let denied = matches!(res, Err(ActionError::PermissionDenied { .. }));
                    prop_assert!(denied);
                    prop_assert_eq!(kernel.revision().value(), last_rev);
                }
                1 => {
                    let res = kernel.dispatch(ActionRequest::new(
                        trusted.clone(),
                        "add",
                        json!({ "d": delta }),
                    ));
                    let applied = matches!(res, Ok(DispatchOutcome::Applied(_)));
                    prop_assert!(applied);
                    prop_assert!(kernel.revision().value() > last_rev);
                    last_rev = kernel.revision().value();
                }
                2 => {
                    let res =
                        kernel.dispatch(ActionRequest::new(trusted.clone(), "peek", json!({})));
                    let applied = matches!(res, Ok(DispatchOutcome::Applied(_)));
                    prop_assert!(applied);
                    prop_assert!(kernel.revision().value() >= last_rev);
                    last_rev = kernel.revision().value();
                }
                _ => {
                    let stale_rev = kernel.revision().value().saturating_add(99);
                    let res = kernel.dispatch(
                        ActionRequest::new(trusted.clone(), "add", json!({ "d": delta }))
                            .with_expected_revision(Revision::new(stale_rev)),
                    );
                    let conflict = matches!(res, Err(ActionError::RevisionConflict { .. }));
                    prop_assert!(conflict);
                    prop_assert_eq!(kernel.revision().value(), last_rev);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 7. InputSequenceGuard: stale mount instance & out-of-order replay rejection
    // -----------------------------------------------------------------------
    #[test]
    fn prop_input_sequence_guard_rejects_stale_mounts_and_out_of_order_replays(
        ops in proptest::collection::vec((0u8..5, 1u64..4, 1u64..32), 1..40),
    ) {
        let mut guard = InputSequenceGuard::new();
        let mut focused: Option<WidgetId> = Some(WidgetId::new(1));
        let mut active_mount = guard.sync_focus(focused);
        let mut stale_mounts: Vec<u64> = Vec::new();
        let mut accepted_max_seq = 0u64;

        for (kind, widget_raw, seq) in ops {
            match kind {
                0 => {
                    // Focus switch allocates a strictly newer mount instance and resets sequence.
                    let next = Some(WidgetId::new(widget_raw));
                    if next != focused {
                        if active_mount > 0 {
                            stale_mounts.push(active_mount);
                        }
                        focused = next;
                        active_mount = guard.sync_focus(focused);
                        accepted_max_seq = 0;
                    }
                }
                1 => {
                    // Backgrounding invalidates active session; subsequent stale events must fail.
                    if active_mount > 0 {
                        stale_mounts.push(active_mount);
                    }
                    guard.invalidate_session();
                    focused = None;
                    active_mount = 0;
                    accepted_max_seq = 0;
                }
                2 => {
                    // Replaying any previously invalidated mount_instance_id must NEVER be accepted.
                    if let Some(&old_mount) = stale_mounts.last() {
                        let decision = guard.validate_inbound(focused, old_mount, seq);
                        prop_assert_ne!(decision, ControlGuardDecision::Accept);
                    }
                }
                _ => {
                    if focused.is_some() && active_mount > 0 {
                        let decision = guard.validate_inbound(focused, active_mount, seq);
                        if seq <= accepted_max_seq {
                            prop_assert_ne!(decision, ControlGuardDecision::Accept);
                        } else {
                            prop_assert_eq!(decision, ControlGuardDecision::Accept);
                            accepted_max_seq = seq;
                        }
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 8. IncrementalA11yTracker + apply_a11y_update == full A11ySnapshotDto oracle
    // -----------------------------------------------------------------------
    #[test]
    fn prop_a11y_incremental_patch_equals_full_snapshot_oracle(
        frames in proptest::collection::vec(
            (
                any::<bool>(),
                proptest::collection::vec((0u8..8, 0u16..500), 1..8),
            ),
            1..12,
        ),
    ) {
        let mut tracker = IncrementalA11yTracker::new(true);
        let mut reconstructed: Option<A11ySnapshotDto> = None;

        for (step, (sr_active, items)) in frames.into_iter().enumerate() {
            tracker.set_screen_reader_active(sr_active);

            let mut b = SemanticTreeBuilder::new();
            let root = b
                .set_root(
                    SemanticNodeDraft::new(SemanticKey::new("app").expect("key"), SemanticRole::Document)
                        .with_label("App"),
                )
                .expect("root");
            let mut seen = std::collections::BTreeSet::new();
            for (slot, val) in items {
                if !seen.insert(slot) {
                    continue;
                }
                let key = SemanticKey::new(format!("app/item_{slot}")).expect("item key");
                b.add_child(
                    root,
                    SemanticNodeDraft::new(key, SemanticRole::Button)
                        .with_label(format!("Item {slot}"))
                        .with_value(val.to_string()),
                )
                .expect("child");
            }
            let sem = b.build().expect("valid semantic tree");
            let tree = AccessibilityTree::project(
                A11yProjectionInput::new(&sem).with_revision(Revision::new((step + 1) as u64)),
            );

            if !sr_active {
                prop_assert!(tracker.next_update(&tree).is_none());
                reconstructed = None;
                continue;
            }

            if let Some(patch) = tracker.next_update(&tree) {
                reconstructed = Some(apply_a11y_update(reconstructed.as_ref(), &patch));
            }
            let full = A11ySnapshotDto::from(&tree);
            let cur = reconstructed.as_ref().expect("bootstrap snapshot present");
            prop_assert_eq!(cur.root_id, full.root_id);
            prop_assert_eq!(cur.focus_id, full.focus_id);
            prop_assert_eq!(cur.nodes.len(), full.nodes.len());
            let cur_map: std::collections::BTreeMap<_, _> =
                cur.nodes.iter().map(|n| (n.id, n)).collect();
            let full_map: std::collections::BTreeMap<_, _> =
                full.nodes.iter().map(|n| (n.id, n)).collect();
            prop_assert_eq!(cur_map.len(), full_map.len());
            for (id, a) in cur_map {
                let b_node = full_map.get(&id).expect("node id present in full snapshot");
                prop_assert_eq!(&a.label, &b_node.label);
                prop_assert_eq!(&a.value, &b_node.value);
                prop_assert_eq!(a.native_identifier(), b_node.native_identifier());
            }
        }
    }
}
