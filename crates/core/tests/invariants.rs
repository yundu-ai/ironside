//! Formal/exhaustive invariant proofs and property tests for `ironside-core` (`CapabilityPolicy`,
//! `SemanticKey`, and `SemanticTree`).

use ironside_core::agent::{
    ActionRisk, Actor, ActorKind, ActorSelector, CapabilityEffect, CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    NodeId, SemanticKey, SemanticNode, SemanticNodeDraft, SemanticRole, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError,
};
use proptest::prelude::*;

fn valid_segment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[A-Za-z0-9_:-][A-Za-z0-9._:-]{0,8}",
        "\\.[A-Za-z0-9_:-][A-Za-z0-9._:-]{0,6}",
        "\\.\\.\\.{1,3}",
    ]
}

fn valid_semantic_key() -> impl Strategy<Value = SemanticKey> {
    prop::collection::vec(valid_segment(), 1..=5)
        .prop_map(|segs| SemanticKey::new(segs.join("/")).expect("generated valid key"))
}

fn actor_kind_strategy() -> impl Strategy<Value = ActorKind> {
    prop_oneof![
        Just(ActorKind::Human),
        Just(ActorKind::Agent),
        Just(ActorKind::System),
        Just(ActorKind::Plugin),
    ]
}

fn action_risk_strategy() -> impl Strategy<Value = ActionRisk> {
    prop_oneof![
        Just(ActionRisk::Read),
        Just(ActionRisk::Write),
        Just(ActionRisk::Destructive),
        Just(ActionRisk::External),
    ]
}

fn effect_strategy() -> impl Strategy<Value = CapabilityEffect> {
    prop_oneof![
        Just(CapabilityEffect::Allow),
        Just(CapabilityEffect::RequireApproval),
        Just(CapabilityEffect::Deny),
    ]
}

fn actor_strategy() -> impl Strategy<Value = Actor> {
    (actor_kind_strategy(), prop_oneof![Just("a"), Just("b")]).prop_map(|(kind, id)| Actor {
        kind,
        id: id.to_string(),
        session_id: None,
    })
}

fn actor_selector_strategy() -> impl Strategy<Value = ActorSelector> {
    prop_oneof![
        Just(ActorSelector::Any),
        actor_kind_strategy().prop_map(|kind| ActorSelector::Kind { kind }),
        (actor_kind_strategy(), prop_oneof![Just("a"), Just("b")]).prop_map(|(kind, id)| {
            ActorSelector::Exact {
                kind,
                id: id.to_string(),
            }
        }),
    ]
}

fn action_pattern_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some("*".to_string())),
        Just(Some("todo.*".to_string())),
        Just(Some("todo.add".to_string())),
        Just(Some("todo.delete".to_string())),
        Just(Some("notes.*".to_string())),
    ]
}

fn target_prefix_strategy() -> impl Strategy<Value = Option<SemanticKey>> {
    prop_oneof![
        Just(None),
        Just(Some(SemanticKey::new("app").unwrap())),
        Just(Some(SemanticKey::new("app/list").unwrap())),
        Just(Some(SemanticKey::new("app/list/item:1").unwrap())),
        Just(Some(SemanticKey::new("app/settings").unwrap())),
    ]
}

fn capability_rule_strategy() -> impl Strategy<Value = CapabilityRule> {
    (
        actor_selector_strategy(),
        action_pattern_strategy(),
        prop::option::of(action_risk_strategy()),
        prop::option::of(action_risk_strategy()),
        target_prefix_strategy(),
        effect_strategy(),
    )
        .prop_map(
            |(actor, action_pattern, max_risk, min_risk, target_prefix, effect)| CapabilityRule {
                actor,
                action_pattern,
                max_risk,
                min_risk,
                target_prefix,
                effect,
            },
        )
}

fn severity(effect: CapabilityEffect) -> u8 {
    match effect {
        CapabilityEffect::Allow => 0,
        CapabilityEffect::RequireApproval => 1,
        CapabilityEffect::Deny => 2,
    }
}

fn sample_targets() -> Vec<Option<SemanticKey>> {
    vec![
        None,
        Some(SemanticKey::new("app").unwrap()),
        Some(SemanticKey::new("app/list").unwrap()),
        Some(SemanticKey::new("app/list/item:1").unwrap()),
        Some(SemanticKey::new("app/list/item:1/title").unwrap()),
        Some(SemanticKey::new("app/list/item:2").unwrap()),
        Some(SemanticKey::new("app/settings").unwrap()),
        Some(SemanticKey::new("other").unwrap()),
    ]
}

/// Exhaustive proof over the finite prefix lattice: `CapabilityPolicy::may_invoke_action` is both
/// sound and complete with respect to `evaluate` across all single- and two-rule combinations.
#[test]
fn exhaustive_proof_capability_policy_lattice_and_may_invoke_completeness() {
    let prefixes = [
        None,
        Some(SemanticKey::new("app").unwrap()),
        Some(SemanticKey::new("app/list").unwrap()),
        Some(SemanticKey::new("app/list/item:1").unwrap()),
    ];
    let effects = [
        CapabilityEffect::Allow,
        CapabilityEffect::RequireApproval,
        CapabilityEffect::Deny,
    ];
    let actor = Actor::agent("bot");
    let universe = sample_targets();

    for p1 in &prefixes {
        for e1 in effects {
            for p2 in &prefixes {
                for e2 in effects {
                    let policy = CapabilityPolicy {
                        rules: vec![
                            CapabilityRule {
                                actor: ActorSelector::Kind {
                                    kind: ActorKind::Agent,
                                },
                                action_pattern: Some("todo.*".into()),
                                max_risk: None,
                                min_risk: None,
                                target_prefix: p1.clone(),
                                effect: e1,
                            },
                            CapabilityRule {
                                actor: ActorSelector::Kind {
                                    kind: ActorKind::Agent,
                                },
                                action_pattern: Some("todo.delete".into()),
                                max_risk: None,
                                min_risk: None,
                                target_prefix: p2.clone(),
                                effect: e2,
                            },
                        ],
                    };

                    // Order-invariance (commutativity)
                    let reversed = CapabilityPolicy {
                        rules: vec![policy.rules[1].clone(), policy.rules[0].clone()],
                    };
                    for target in &universe {
                        assert_eq!(
                            policy.evaluate(
                                &actor,
                                "todo.delete",
                                ActionRisk::Write,
                                target.as_ref()
                            ),
                            reversed.evaluate(
                                &actor,
                                "todo.delete",
                                ActionRisk::Write,
                                target.as_ref()
                            ),
                        );
                    }

                    // Soundness & completeness of `may_invoke_action`
                    let exists_non_deny = universe.iter().any(|t| {
                        policy.evaluate(&actor, "todo.delete", ActionRisk::Write, t.as_ref())
                            != CapabilityEffect::Deny
                    });
                    assert_eq!(
                        policy.may_invoke_action(&actor, "todo.delete", ActionRisk::Write),
                        exists_non_deny,
                        "may_invoke_action violated completeness for p1={p1:?} e1={e1:?} p2={p2:?} e2={e2:?}"
                    );
                }
            }
        }
    }
}

proptest! {
    /// `CapabilityPolicy::evaluate` obeys Default-Deny, strict precedence (`Deny > RequireApproval > Allow`),
    /// rule-order commutativity, idempotence, and `may_invoke_action` soundness & completeness.
    #[test]
    fn prop_capability_policy_algebraic_invariants(
        rules in prop::collection::vec(capability_rule_strategy(), 0..10),
        actor in actor_strategy(),
        action in prop_oneof![Just("todo.add"), Just("todo.delete"), Just("notes.read"), Just("other")],
        risk in action_risk_strategy(),
        extra_rule in capability_rule_strategy(),
    ) {
        let policy = CapabilityPolicy { rules: rules.clone() };
        let mut rev_rules = rules.clone();
        rev_rules.reverse();
        let reversed = CapabilityPolicy { rules: rev_rules };

        let mut dup_rules = rules.clone();
        dup_rules.extend(rules.iter().cloned());
        let duplicated = CapabilityPolicy { rules: dup_rules };

        let mut with_extra_rules = rules;
        with_extra_rules.push(extra_rule.clone());
        let extended = CapabilityPolicy { rules: with_extra_rules };

        let targets = sample_targets();
        let mut any_non_deny = false;

        for target in &targets {
            let eff = policy.evaluate(&actor, action, risk, target.as_ref());
            if eff != CapabilityEffect::Deny {
                any_non_deny = true;
            }

            // Default-Deny on empty policy
            if policy.rules.is_empty() {
                prop_assert_eq!(eff, CapabilityEffect::Deny);
            }
            // Commutativity & idempotence
            prop_assert_eq!(eff, reversed.evaluate(&actor, action, risk, target.as_ref()));
            prop_assert_eq!(eff, duplicated.evaluate(&actor, action, risk, target.as_ref()));

            // Adding a matching rule only escalates severity (or grants if previously unmatched)
            let eff_ext = extended.evaluate(&actor, action, risk, target.as_ref());
            let previously_matched = policy
                .rules
                .iter()
                .any(|r| r.matches(&actor, action, risk, target.as_ref()));
            if previously_matched {
                prop_assert!(severity(eff_ext) >= severity(eff));
                if extra_rule.matches(&actor, action, risk, target.as_ref())
                    && extra_rule.effect == CapabilityEffect::Deny
                {
                    prop_assert_eq!(eff_ext, CapabilityEffect::Deny);
                }
            }
        }

        // Soundness & completeness of `may_invoke_action`
        prop_assert_eq!(
            policy.may_invoke_action(&actor, action, risk),
            any_non_deny
        );
    }

    /// `SemanticKey::matches_prefix` is a partial order (reflexive, antisymmetric, transitive)
    /// and never confuses sibling prefixes (e.g. `item-1` vs `item-10`).
    #[test]
    fn prop_semantic_key_prefix_partial_order_and_isolation(
        a in valid_semantic_key(),
        b in valid_semantic_key(),
        c in valid_semantic_key(),
        suffix in "[A-Za-z0-9_:-]{1,4}",
    ) {
        // Reflexive
        prop_assert!(a.matches_prefix(&a));

        // Antisymmetric
        if a.matches_prefix(&b) && b.matches_prefix(&a) {
            prop_assert_eq!(&a, &b);
        }

        // Transitive
        if a.matches_prefix(&b) && b.matches_prefix(&c) {
            prop_assert!(a.matches_prefix(&c));
        }

        // Child path always matches parent, sibling with extended final segment never does
        let child = SemanticKey::new(format!("{a}/{suffix}")).unwrap();
        let sibling = SemanticKey::new(format!("{a}{suffix}")).unwrap();
        prop_assert!(child.matches_prefix(&a));
        prop_assert!(!a.matches_prefix(&child));
        prop_assert!(!sibling.matches_prefix(&a));

        // JSON roundtrip preserves exact key
        let json = serde_json::to_string(&a).unwrap();
        let decoded: SemanticKey = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(decoded, a);
    }

    /// `SemanticTree` structural invariant: valid builder trees always survive `from_nodes` and
    /// JSON roundtrip, while orphan nodes, shared DAG children, duplicate children, parent mismatches,
    /// cycles, and mismatched JSON map keys are unconditionally rejected.
    #[test]
    fn prop_semantic_tree_structural_invariant(
        parent_choices in prop::collection::vec(0usize..12, 1..10),
    ) {
        let mut builder = SemanticTreeBuilder::new();
        let root = builder
            .set_root(SemanticNodeDraft::new(
                SemanticKey::new("root").unwrap(),
                SemanticRole::Document,
            ))
            .unwrap();
        let mut ids = vec![root];
        for (idx, choice) in parent_choices.iter().enumerate() {
            let parent = ids[choice % ids.len()];
            let id = builder
                .add_child(
                    parent,
                    SemanticNodeDraft::new(
                        SemanticKey::new(format!("root/n{idx}")).unwrap(),
                        SemanticRole::Region,
                    ),
                )
                .unwrap();
            ids.push(id);
        }
        let tree = builder.build().expect("builder produces valid tree");

        // Roundtrip through JSON validates and rebuilds key_index
        let encoded = serde_json::to_value(&tree).unwrap();
        let decoded: SemanticTree = serde_json::from_value(encoded.clone()).unwrap();
        prop_assert_eq!(&decoded, &tree);
        for node in tree.nodes().values() {
            prop_assert_eq!(decoded.get_by_key(&node.key).map(|n| n.id), Some(node.id));
        }

        // Counterexample 1: corrupt a non-root node's `parent` pointer -> rejected
        if ids.len() >= 2 {
            let mut nodes: Vec<SemanticNode> = tree.nodes().values().cloned().collect();
            let target_id = ids[1];
            for n in &mut nodes {
                if n.id == target_id {
                    n.parent = None;
                }
            }
            let res = SemanticTree::from_nodes(root, nodes);
            let is_parent_mismatch = matches!(res, Err(SemanticTreeError::ParentMismatch { .. }));
            prop_assert!(is_parent_mismatch, "expected ParentMismatch, got {:?}", res);
        }

        // Counterexample 2: add an unreachable orphan node -> rejected
        let mut with_orphan: Vec<SemanticNode> = tree.nodes().values().cloned().collect();
        with_orphan.push(SemanticNode {
            id: NodeId::new(999),
            key: SemanticKey::new("orphan").unwrap(),
            parent: None,
            role: SemanticRole::Text,
            label: None,
            value: None,
            description: None,
            state: Default::default(),
            payload: Default::default(),
            actions: Vec::new(),
            children: Vec::new(),
        });
        prop_assert_eq!(
            SemanticTree::from_nodes(root, with_orphan),
            Err(SemanticTreeError::UnreachableNode(NodeId::new(999)))
        );

        // Counterexample 3: DAG shared child (two parents reference same child) -> rejected
        if ids.len() >= 3 {
            let mut dag_nodes: Vec<SemanticNode> = tree.nodes().values().cloned().collect();
            let shared_child = ids[2];
            let first_parent = tree.get(shared_child).unwrap().parent.unwrap();
            let other_parent = ids.iter().copied().find(|&id| id != first_parent && id != shared_child).unwrap();
            for n in &mut dag_nodes {
                if n.id == other_parent {
                    n.children.push(shared_child);
                }
            }
            let dag_res = SemanticTree::from_nodes(root, dag_nodes);
            let rejected = matches!(
                dag_res,
                Err(
                    SemanticTreeError::SharedChild { .. }
                        | SemanticTreeError::CycleDetected(_)
                        | SemanticTreeError::ParentMismatch { .. }
                )
            );
            prop_assert!(rejected, "expected DAG rejection, got {:?}", dag_res);
        }

        // Counterexample 4: duplicate child inside the same parent -> rejected
        if ids.len() >= 2 {
            let mut dup_nodes: Vec<SemanticNode> = tree.nodes().values().cloned().collect();
            let first_child = ids[1];
            let parent_id = tree.get(first_child).unwrap().parent.unwrap();
            for n in &mut dup_nodes {
                if n.id == parent_id {
                    n.children.push(first_child);
                }
            }
            prop_assert_eq!(
                SemanticTree::from_nodes(root, dup_nodes),
                Err(SemanticTreeError::DuplicateChild {
                    parent: parent_id,
                    child: first_child
                })
            );
        }

        // Counterexample 5: disconnected cycle not reachable from root -> rejected
        let mut disc_cycle: Vec<SemanticNode> = tree.nodes().values().cloned().collect();
        let c1 = NodeId::new(901);
        let c2 = NodeId::new(902);
        disc_cycle.push(SemanticNode {
            id: c1,
            key: SemanticKey::new("cycle/a").unwrap(),
            parent: Some(c2),
            role: SemanticRole::Region,
            label: None,
            value: None,
            description: None,
            state: Default::default(),
            payload: Default::default(),
            actions: Vec::new(),
            children: vec![c2],
        });
        disc_cycle.push(SemanticNode {
            id: c2,
            key: SemanticKey::new("cycle/b").unwrap(),
            parent: Some(c1),
            role: SemanticRole::Region,
            label: None,
            value: None,
            description: None,
            state: Default::default(),
            payload: Default::default(),
            actions: Vec::new(),
            children: vec![c1],
        });
        prop_assert!(matches!(
            SemanticTree::from_nodes(root, disc_cycle),
            Err(SemanticTreeError::UnreachableNode(_))
        ));

        // Counterexample 6: Deserialize rejects empty / missing-root / mismatched-map-key JSON
        let bad_empty = serde_json::json!({ "root": 1, "nodes": {} });
        prop_assert!(serde_json::from_value::<SemanticTree>(bad_empty).is_err());

        let mut bad_map_key = encoded;
        if let Some(obj) = bad_map_key.get_mut("nodes").and_then(|v| v.as_object_mut()) {
            let root_entry = obj.remove(&root.value().to_string()).unwrap();
            obj.insert("777".to_string(), root_entry);
        }
        prop_assert!(serde_json::from_value::<SemanticTree>(bad_map_key).is_err());
    }
}
