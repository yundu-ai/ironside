use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::agent::{
    ActionRequest, ActionRisk, Actor, ApprovalId, ApprovalRecord, ApprovalStatus, LogicalTick,
    Revision,
};
use crate::geometry::Rect;
use crate::semantic::{
    LiveRegionPoliteness, MediaMetadata, MediaPlaybackState, MediaTrackData, MediaTrackKind,
    SemanticKey, SemanticNodeDraft, SemanticPayload, SemanticRole, SemanticState,
    SemanticTreeBuilder, VectorGraphicData, VectorPrimitive, WebVttCue,
};
use crate::types::WidgetId;

use super::*;

#[test]
fn test_accessibility_tree_manual_node_compat() {
    let mut tree = AccessibilityTree::new();
    let id = A11yNodeId(1);
    tree.add_node(AccessibleNode {
        id,
        widget_id: WidgetId(1),
        semantic_key: None,
        role: Role::Button,
        label: Some("Click me".to_string()),
        value: None,
        description: None,
        state: State::default(),
        children: Vec::new(),
        child_ids: Vec::new(),
        bounds: Rect::new(0.0, 0.0, 100.0, 30.0),
        supported_actions: vec![A11yActionKind::Focus, A11yActionKind::Click],
    });
    assert_eq!(tree.nodes.len(), 1);
}

#[test]
fn stable_a11y_node_ids_survive_builder_reorder_and_head_deletion() {
    let build = |items: &[(&str, &str)]| {
        let mut b = SemanticTreeBuilder::new();
        let root = b
            .set_root(SemanticNodeDraft::new(
                SemanticKey::new("todo/root").unwrap(),
                SemanticRole::Document,
            ))
            .unwrap();
        let list = b
            .add_child(
                root,
                SemanticNodeDraft::new(SemanticKey::new("todo/list").unwrap(), SemanticRole::List),
            )
            .unwrap();
        for (key, label) in items {
            b.add_child(
                list,
                SemanticNodeDraft::new(SemanticKey::new(*key).unwrap(), SemanticRole::ListItem)
                    .with_label(*label),
            )
            .unwrap();
        }
        b.build().unwrap()
    };

    let t1 = build(&[
        ("todo/list/item:1", "First"),
        ("todo/list/item:2", "Second"),
        ("todo/list/item:3", "Third"),
    ]);
    // Delete head item and reverse remaining insertion order; transient NodeIds shift completely.
    let t2 = build(&[
        ("todo/list/item:3", "Third"),
        ("todo/list/item:2", "Second"),
    ]);

    let a1 = AccessibilityTree::from_semantic_tree(&t1);
    let a2 = AccessibilityTree::from_semantic_tree(&t2);

    let k2 = SemanticKey::new("todo/list/item:2").unwrap();
    let k3 = SemanticKey::new("todo/list/item:3").unwrap();
    assert_eq!(a1.id_for_key(&k2), a2.id_for_key(&k2));
    assert_eq!(a1.id_for_key(&k3), a2.id_for_key(&k3));
    assert_ne!(a1.id_for_key(&k2).unwrap().value(), 0);
    assert_ne!(a1.id_for_key(&k2), a1.id_for_key(&k3));
}

#[test]
fn projects_all_eight_families_media_tracks_vectors_and_synthetic_approvals() {
    let mut b = SemanticTreeBuilder::new();
    let root = b
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label("Studio"),
        )
        .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(SemanticKey::new("app/h1").unwrap(), SemanticRole::Heading)
            .with_label("Overview")
            .with_state(SemanticState {
                heading_level: Some(1),
                ..SemanticState::default()
            }),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(SemanticKey::new("app/video").unwrap(), SemanticRole::Video)
            .with_label("Demo Feed")
            .with_payload(SemanticPayload::Media(MediaMetadata {
                src: "synthetic://demo".into(),
                playback_state: MediaPlaybackState::Playing,
                current_time_ms: 1500,
                duration_ms: Some(10_000),
                muted: false,
                volume: 0.9,
                tracks: vec![MediaTrackData {
                    id: "en".into(),
                    kind: MediaTrackKind::Subtitles,
                    lang: "en".into(),
                    label: "English".into(),
                    active: true,
                    cues: vec![WebVttCue {
                        start_ms: 1000,
                        end_ms: 3000,
                        text: "Active caption".into(),
                    }],
                }],
            })),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("app/chart").unwrap(),
            SemanticRole::VectorGraphic,
        )
        .with_payload(SemanticPayload::VectorGraphic(VectorGraphicData {
            title: "Latency Chart".into(),
            description: Some("P99 under 1ms".into()),
            view_box: [0.0, 0.0, 100.0, 60.0],
            primitives: vec![VectorPrimitive::Text {
                x: 5.0,
                y: 10.0,
                content: "0.5ms".into(),
                fill: None,
                font_size: None,
            }],
        })),
    )
    .unwrap();

    let semantic = b.build().unwrap();
    let pending = vec![ApprovalRecord {
        id: ApprovalId::new(7),
        request: ActionRequest::new(Actor::agent("bot"), "todo.delete", json!({ "id": 1 })),
        risk: ActionRisk::Destructive,
        impact_summary: "Delete task #1".into(),
        requested_at_revision: Revision::new(3),
        created_at: LogicalTick::new(10),
        expires_at: None,
        status: ApprovalStatus::Pending,
        decided_by: None,
        decision_reason: None,
        decided_at: None,
        execution_revision: None,
    }];

    let mut bounds = BTreeMap::new();
    let video_key = SemanticKey::new("app/video").unwrap();
    bounds.insert(video_key.clone(), Rect::new(10.0, 20.0, 320.0, 180.0));

    let a11y = AccessibilityTree::project(
        A11yProjectionInput::new(&semantic)
            .with_revision(Revision::new(4))
            .with_scale_factor(2.0)
            .with_bounds(&bounds)
            .with_pending_approvals(&pending)
            .with_last_notice(Some("Saved")),
    );

    assert_eq!(a11y.revision, Revision::new(4));
    assert_eq!(a11y.scale_factor, 2.0);
    assert_eq!(
        a11y.get_by_semantic_key(&SemanticKey::new("app/h1").unwrap())
            .unwrap()
            .role,
        Role::Heading
    );
    let video = a11y.get_by_semantic_key(&video_key).unwrap();
    assert_eq!(video.role, Role::Video);
    assert_eq!(video.bounds, Rect::new(10.0, 20.0, 320.0, 180.0));
    assert!(
        video
            .description
            .as_deref()
            .unwrap()
            .contains("Active caption")
    );

    let chart = a11y
        .get_by_semantic_key(&SemanticKey::new("app/chart").unwrap())
        .unwrap();
    assert_eq!(chart.role, Role::GraphicsObject);
    assert_eq!(chart.label.as_deref(), Some("Latency Chart"));
    assert!(chart.description.as_deref().unwrap().contains("0.5ms"));

    let approvals_region = a11y
        .get_by_semantic_key(&SemanticKey::new(APPROVALS_ROOT_KEY).unwrap())
        .unwrap();
    assert_eq!(
        approvals_region.state.live_region,
        LiveRegionPoliteness::Assertive
    );
    let approve_key = approval_action_key(ApprovalId::new(7), "approve");
    assert_eq!(
        parse_approval_action_key(&approve_key),
        Some((ApprovalId::new(7), true))
    );
    assert_eq!(
        a11y.get_by_semantic_key(&approve_key).unwrap().role,
        Role::Button
    );
    assert_eq!(
        a11y.get_by_semantic_key(&SemanticKey::new(NOTICE_KEY).unwrap())
            .unwrap()
            .state
            .live_region,
        LiveRegionPoliteness::Polite
    );
}

#[test]
fn diff_emits_minimal_orphan_free_updates_and_short_circuits_empty_frames() {
    let build_tree = |items: &[(&str, &str)], focused: Option<&str>, notice: Option<&str>| {
        let mut b = SemanticTreeBuilder::new();
        let root = b
            .set_root(SemanticNodeDraft::new(
                SemanticKey::new("todo/root").unwrap(),
                SemanticRole::Document,
            ))
            .unwrap();
        let list = b
            .add_child(
                root,
                SemanticNodeDraft::new(SemanticKey::new("todo/list").unwrap(), SemanticRole::List),
            )
            .unwrap();
        for (k, lbl) in items {
            b.add_child(
                list,
                SemanticNodeDraft::new(SemanticKey::new(*k).unwrap(), SemanticRole::ListItem)
                    .with_label(*lbl),
            )
            .unwrap();
        }
        let sem = b.build().unwrap();
        let fkey = focused.map(|s| SemanticKey::new(s).unwrap());
        AccessibilityTree::project(
            A11yProjectionInput::new(&sem)
                .with_focused_key(fkey.as_ref())
                .with_last_notice(notice),
        )
    };

    let t1 = build_tree(
        &[("todo/list/item:1", "A"), ("todo/list/item:2", "B")],
        Some("todo/list/item:1"),
        None,
    );
    let full = AccessibilityTree::diff(None, &t1);
    assert!(full.is_full_tree);
    assert_eq!(full.updated_nodes.len(), t1.nodes.len());

    // Identical projection must short-circuit to empty update.
    let noop = AccessibilityTree::diff(Some(&t1), &t1);
    assert!(noop.is_empty());

    // Removing item:1 and adding a polite notice only updates parent + root + notice, removing item:1.
    let t2 = build_tree(
        &[("todo/list/item:2", "B")],
        Some("todo/list/item:2"),
        Some("Deleted A"),
    );
    let delta = AccessibilityTree::diff(Some(&t1), &t2);
    assert!(!delta.is_full_tree);
    assert!(delta.focus_changed);
    let removed_set: BTreeSet<A11yNodeId> = delta.removed_nodes.iter().copied().collect();
    let updated_set: BTreeSet<A11yNodeId> = delta.updated_nodes.iter().map(|n| n.id).collect();
    assert!(removed_set.is_disjoint(&updated_set));
    assert!(
        removed_set.contains(
            &t1.id_for_key(&SemanticKey::new("todo/list/item:1").unwrap())
                .unwrap()
        )
    );
    assert_eq!(delta.live_announcements.len(), 1);
    assert_eq!(
        delta.live_announcements[0].politeness,
        LiveRegionPoliteness::Polite
    );

    // DTO roundtrip check.
    let snap_dto = A11ySnapshotDto::from(&t2);
    let delta_dto = A11yTreeUpdateDto::from(&delta);
    let snap_json = serde_json::to_string(&snap_dto).unwrap();
    let delta_json = serde_json::to_string(&delta_dto).unwrap();
    assert_eq!(
        serde_json::from_str::<A11ySnapshotDto>(&snap_json).unwrap(),
        snap_dto
    );
    assert_eq!(
        serde_json::from_str::<A11yTreeUpdateDto>(&delta_json).unwrap(),
        delta_dto
    );
}
