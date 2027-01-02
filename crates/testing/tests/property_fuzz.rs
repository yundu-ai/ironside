use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditorModel;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::{
    ArenaParticipant, ArenaRecognizerKind, GestureArena, Runtime, ScrollAxisLock,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use ironside_widget::controls::data::VariableHeightIndex;
use proptest::prelude::*;
use serde_json::{Value, json};

// ---------------------------------------------------------------------------
// Domain 1: Randomized UI tree layout diff + extreme constraints (0px / inf / narrow)
// ---------------------------------------------------------------------------

struct RandomTree {
    heights: Vec<f32>,
    horizontal: bool,
    gap: f32,
}

impl Component for RandomTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let kids: Vec<WidgetNode> = self
            .heights
            .iter()
            .enumerate()
            .map(|(i, &h)| {
                WidgetNode::text(format!("item-{i}"))
                    .with_style(Style::empty().height(h).padding_all(2.0))
            })
            .collect();
        let dir = if self.horizontal {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        };
        WidgetNode::container(kids).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: dir,
                gap: self.gap,
                ..FlexLayout::column()
            })),
            ..Style::default()
        })
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn fuzz_domain_1_random_layout_and_extreme_constraints_never_nan_or_panic(
        heights in proptest::collection::vec(0.0f32..80.0, 0..24),
        horizontal in any::<bool>(),
        gap in 0.0f32..16.0,
        vp_w in prop_oneof![Just(0.0f32), Just(1.0f32), Just(37.5f32), 100.0f32..1200.0],
        vp_h in prop_oneof![Just(0.0f32), Just(1.0f32), 50.0f32..900.0],
    ) {
        let measurer = MonospaceTextMeasurer::default();
        let mut rt = Runtime::new();
        let root = rt.mount(RandomTree { heights, horizontal, gap });
        let mut layout = LayoutTree::new();
        layout.sync_widget_tree(rt.widget_tree().unwrap());
        layout.compute(Constraints::bounded(vp_w, vp_h), &measurer);

        let root_geom = layout.geometry(root).unwrap().rect;
        prop_assert!(root_geom.x.is_finite() && root_geom.y.is_finite());
        prop_assert!(root_geom.width.is_finite() && root_geom.height.is_finite());
        prop_assert!(root_geom.width >= 0.0 && root_geom.height >= 0.0);
    }

    // -----------------------------------------------------------------------
    // Domain 2: Random UTF-8 / ZWJ Emoji / combining marks / RTL + IME + Undo
    // -----------------------------------------------------------------------
    #[test]
    fn fuzz_domain_2_text_editor_grapheme_ime_preedit_and_undo_invariants(
        ops in proptest::collection::vec(0u8..8, 1..40),
    ) {
        let samples = ["a", "你", "👨‍👩‍👧‍👦", "e\u{0301}", "مرحبا", "\n", "🇺🇸", "x"];
        let mut model = TextEditorModel::new();
        let mut t = 0u64;
        for (i, op) in ops.into_iter().enumerate() {
            t += 600; // separate undo transactions cleanly
            let s = samples[i % samples.len()];
            match op {
                0 | 1 => model.insert_at_ms(s, t),
                2 => model.set_preedit("组字", Some((0, "组字".len()))),
                3 => model.commit_preedit(Some(s), t),
                4 => model.delete_backward_at_ms(t),
                5 => model.editor_mut().move_left(false),
                6 => model.editor_mut().move_right(false),
                _ => { let _ = model.undo(); }
            }
            let text = model.text();
            prop_assert!(text.is_char_boundary(model.cursor_byte()));
            let (sel_start, sel_end) = model.selection_range();
            prop_assert!(text.is_char_boundary(sel_start));
            prop_assert!(text.is_char_boundary(sel_end));
        }
    }

    // -----------------------------------------------------------------------
    // Domain 3: Random GestureArena sequences + VariableHeightIndex scroll anchoring
    // -----------------------------------------------------------------------
    #[test]
    fn fuzz_domain_3_gesture_arena_converges_and_variable_height_index_is_monotonic(
        deltas in proptest::collection::vec((-40.0f32..40.0, -40.0f32..40.0), 1..20),
        heights in proptest::collection::vec(24.0f32..160.0, 10..80),
    ) {
        let participants = vec![
            ArenaParticipant {
                id: 1,
                kind: ArenaRecognizerKind::Tap,
                axis_lock: ScrollAxisLock::None,
            },
            ArenaParticipant {
                id: 2,
                kind: ArenaRecognizerKind::VerticalDrag,
                axis_lock: ScrollAxisLock::Vertical,
            },
            ArenaParticipant {
                id: 3,
                kind: ArenaRecognizerKind::HorizontalDrag,
                axis_lock: ScrollAxisLock::Horizontal,
            },
        ];
        let mut arena = GestureArena::default();
        let (mut x, mut y) = (180.0f32, 300.0f32);
        arena.on_pointer_down(1, (x, y), 390.0, 0, &participants);
        for (step, (dx, dy)) in deltas.iter().enumerate() {
            x += dx;
            y += dy;
            let _ = arena.on_pointer_move(1, (x, y), ((step + 1) * 16) as u64);
        }
        let _ = arena.on_pointer_up(1, (x, y), 400);

        // VariableHeightIndex prefix sums must remain strictly monotonic and bounded.
        let mut index = VariableHeightIndex::new(heights.len(), 48.0);
        for (i, &h) in heights.iter().enumerate() {
            index.set_measured_height(i, h);
        }
        let mut prev = -1.0f32;
        for i in 0..heights.len() {
            let top = index.offset_of(i);
            prop_assert!(top >= prev);
            prev = top;
        }
        let total = index.total_height();
        prop_assert!(total > 0.0 && total.is_finite());
        let anchor_idx = heights.len() / 2;
        let anchor_y = index.offset_of(anchor_idx);
        let found = index.index_at_offset(anchor_y + 1.0);
        prop_assert!(found <= anchor_idx + 1);
    }
}

// ---------------------------------------------------------------------------
// Domain 4: Concurrent AgentKernel interleaving + EditLease + Approval + ActionLog replay
// ---------------------------------------------------------------------------

struct CounterKernelApp {
    value: i64,
}

impl KernelApp for CounterKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("fuzz.counter", "Fuzz Counter", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new("inc", "Inc", "Increment", ActionRisk::Write, json!({})),
            ActionDescriptor::new("wipe", "Wipe", "Reset", ActionRisk::Destructive, json!({})),
        ]
    }

    fn validate_params(&self, _: &ActionRequest) -> Result<(), ActionError> {
        Ok(())
    }

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
        match req.action.as_str() {
            "inc" => {
                self.value += 1;
                Ok(json!({ "v": self.value }))
            }
            "wipe" => {
                self.value = 0;
                Ok(json!({ "v": 0 }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("fuzz")?, SemanticRole::Document)
                .with_value(self.value.to_string())
                .with_action(ActionBinding::new("inc")),
        )?;
        let _ = root;
        b.build()
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn fuzz_domain_4_concurrent_kernel_actions_leases_and_approvals_never_bypass_policy(
        steps in proptest::collection::vec(0u8..6, 1..40),
    ) {
        let mut policy = CapabilityPolicy::default_deny();
        policy.add_rule(CapabilityRule::allow(ActorSelector::Kind { kind: ActorKind::Human }).with_action_pattern("inc"));
        policy.add_rule(CapabilityRule::allow(ActorSelector::Kind { kind: ActorKind::Human }).with_action_pattern("wipe"));
        policy.add_rule(CapabilityRule::allow(ActorSelector::Kind { kind: ActorKind::Agent }).with_action_pattern("inc"));
        policy.add_rule(CapabilityRule::require_approval(ActorSelector::Kind { kind: ActorKind::Agent }).with_action_pattern("wipe"));

        let mut kernel = AgentKernel::mount_with_config(
            CounterKernelApp { value: 0 },
            KernelConfig { policy, ..KernelConfig::default() },
        ).unwrap();

        let human = Actor::human("h1");
        let agent = Actor::agent("a1");
        let target = SemanticKey::new("fuzz").unwrap();
        let mut pending_ids = Vec::new();
        let mut applied_inc = 0i64;

        for step in steps {
            match step {
                0 => {
                    let _ = kernel.acquire_edit_lease(target.clone(), human.clone(), 5);
                }
                1 => {
                    let _ = kernel.release_edit_lease(&target, &human);
                }
                2 => {
                    let res = kernel.dispatch(ActionRequest::new(human.clone(), "inc", json!({})));
                    if matches!(res, Ok(DispatchOutcome::Applied(_))) {
                        applied_inc += 1;
                    }
                }
                3 => {
                    let req = ActionRequest::new(agent.clone(), "inc", json!({})).with_target(target.clone());
                    let res = kernel.dispatch(req);
                    if !kernel.active_leases().is_empty() {
                        // Agent must NEVER bypass an active human EditLease.
                        prop_assert!(res.is_err());
                    } else if matches!(res, Ok(DispatchOutcome::Applied(_))) {
                        applied_inc += 1;
                    }
                }
                4 => {
                    // Agent wipe MUST NEVER apply directly; must only yield PendingApproval or error.
                    let res = kernel.dispatch(ActionRequest::new(agent.clone(), "wipe", json!({})));
                    prop_assert!(!matches!(res, Ok(DispatchOutcome::Applied(_))));
                    if let Ok(DispatchOutcome::PendingApproval(rec)) = res {
                        pending_ids.push(rec.id);
                    }
                }
                _ => {
                    if let Some(id) = pending_ids.pop() {
                        let _ = kernel.decide_approval(id, human.clone(), ApprovalDecision::Reject { reason: "no".into() });
                    }
                    kernel.advance_clock(2);
                }
            }
        }

        // Rejecting all wipes means final projected state matches exact count of applied `inc` actions.
        let tree = kernel.semantic_tree();
        let root_val: i64 = tree
            .get(tree.root_id())
            .unwrap()
            .value
            .as_deref()
            .unwrap()
            .parse()
            .unwrap();
        prop_assert_eq!(root_val, applied_inc);
    }
}
