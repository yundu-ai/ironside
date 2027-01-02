use crate::geometry::Rect;
use crate::types::WidgetId;

use super::*;

fn text_snap(id: u64, value: &str) -> NativeControlSnapshot {
    NativeControlSnapshot::from_rect(
        id,
        Rect::new(0.0, 0.0, 200.0, 36.0),
        NativeControlDescriptor::new(NativeControlKind::TextInput {
            value: value.to_string(),
            placeholder: "Name".to_string(),
            keyboard: KeyboardKind::Default,
            return_key: ReturnKeyKind::Done,
            disabled: false,
        }),
    )
}

#[test]
fn descriptor_and_envelope_preserve_forward_and_backward_json_compat() {
    // Legacy descriptor JSON without mount_instance_id / event_sequence decodes cleanly.
    let legacy_desc = r#"{
        "kind":{"kind":"switch","checked":true,"label":"On","disabled":false},
        "corner_radius":8.0,
        "accent_color":null,
        "is_dark":false,
        "sync_revision":3
    }"#;
    let desc: NativeControlDescriptor = serde_json::from_str(legacy_desc).expect("legacy desc");
    assert_eq!(desc.sync_revision, 3);
    assert_eq!(desc.mount_instance_id, 0);
    assert_eq!(desc.event_sequence, 0);

    // Legacy event JSON without mount_instance_id / event_sequence decodes into envelope.
    let legacy_event = r#"{"event":"text_changed","widget_id":7,"value":"hi","revision":4}"#;
    let env: NativeControlEventEnvelope = serde_json::from_str(legacy_event).expect("legacy env");
    assert_eq!(env.mount_instance_id, 0);
    assert_eq!(env.event_sequence, 0);
    assert_eq!(env.effective_sequence(), 4);

    // New envelope JSON with mount_instance_id & event_sequence also decodes as plain NativeControlEvent.
    let new_json = r#"{"event":"text_changed","widget_id":7,"value":"hi","revision":4,"mount_instance_id":9,"event_sequence":11}"#;
    let parsed_env: NativeControlEventEnvelope = serde_json::from_str(new_json).expect("new env");
    assert_eq!(parsed_env.mount_instance_id, 9);
    assert_eq!(parsed_env.event_sequence, 11);
    assert_eq!(parsed_env.effective_sequence(), 11);
    let plain: NativeControlEvent = serde_json::from_str(new_json).expect("plain event compat");
    assert_eq!(plain.widget_id(), WidgetId::new(7));
}

#[test]
fn guard_rejects_stale_mount_instance_and_stale_event_sequence_across_remount() {
    let mut guard = NativeControlGuard::new();
    let wid = WidgetId::new(10);

    // Mount #1 for SemanticKey "form/title".
    let mut snaps = vec![text_snap(10, "v1")];
    let unmounted = guard.reconcile_snapshots(&mut snaps, |_| Some("form/title".into()));
    assert!(unmounted.is_empty());
    let first_mount = snaps[0].mount_instance_id();
    assert_eq!(first_mount, 1);

    // Sequence 1 & 2 accepted; late sequence 1 rejected.
    assert!(
        guard
            .validate_inbound(&NativeControlEventEnvelope::new(
                NativeControlEvent::TextChanged {
                    widget_id: wid,
                    value: "v1a".into(),
                    revision: 1,
                },
                first_mount,
                1,
            ))
            .is_accepted()
    );
    assert!(
        guard
            .validate_inbound(&NativeControlEventEnvelope::new(
                NativeControlEvent::TextChanged {
                    widget_id: wid,
                    value: "v1b".into(),
                    revision: 2,
                },
                first_mount,
                2,
            ))
            .is_accepted()
    );
    assert_eq!(
        guard.validate_inbound(&NativeControlEventEnvelope::new(
            NativeControlEvent::TextChanged {
                widget_id: wid,
                value: "stale-old".into(),
                revision: 1,
            },
            first_mount,
            1,
        )),
        ControlGuardDecision::RejectStaleSequence {
            latest: 2,
            actual: 1
        }
    );

    // Unmount reports SemanticKey for EditLease release and invalidates mount #1.
    let mut empty = Vec::new();
    let removed = guard.reconcile_snapshots(&mut empty, |_| None);
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].semantic_key.as_deref(), Some("form/title"));
    assert_eq!(removed[0].mount_instance_id, first_mount);

    // Remount same WidgetId & same SemanticKey -> strictly incremented mount_instance_id.
    let mut remounted = vec![text_snap(10, "fresh")];
    let _ = guard.reconcile_snapshots(&mut remounted, |_| Some("form/title".into()));
    let second_mount = remounted[0].mount_instance_id();
    assert!(second_mount > first_mount);

    // Late callback carrying mount #1 (even with higher sequence) is rejected.
    assert_eq!(
        guard.validate_inbound(&NativeControlEventEnvelope::new(
            NativeControlEvent::TextChanged {
                widget_id: wid,
                value: "from-old-mount".into(),
                revision: 99,
            },
            first_mount,
            99,
        )),
        ControlGuardDecision::RejectStaleMountInstance {
            expected: second_mount,
            actual: first_mount,
        }
    );
}

#[test]
fn host_snapshot_evaluation_protects_in_flight_typing_and_drops_old_mounts() {
    assert_eq!(
        NativeControlGuard::evaluate_host_snapshot(2, 5, 3, true, 1, 9, 9),
        SnapshotApplyDecision::DropStaleSnapshot
    );
    assert_eq!(
        NativeControlGuard::evaluate_host_snapshot(2, 5, 3, true, 3, 1, 0),
        SnapshotApplyDecision::RemountAndApply
    );
    assert_eq!(
        NativeControlGuard::evaluate_host_snapshot(2, 5, 4, true, 2, 5, 2),
        SnapshotApplyDecision::ApplyGeometryOnlySkipValue
    );
    assert_eq!(
        NativeControlGuard::evaluate_host_snapshot(2, 5, 4, true, 2, 6, 4),
        SnapshotApplyDecision::ApplyFull
    );
}

#[test]
fn ime_input_sequence_guard_invalidates_on_focus_switch_and_background() {
    let mut ime_guard = InputSequenceGuard::new();
    let w1 = WidgetId::new(1);
    let w2 = WidgetId::new(2);

    let m1 = ime_guard.sync_focus(Some(w1));
    assert_eq!(m1, 1);
    assert!(ime_guard.validate_inbound(Some(w1), m1, 1).is_accepted());
    assert!(ime_guard.validate_inbound(Some(w1), m1, 2).is_accepted());
    assert_eq!(
        ime_guard.validate_inbound(Some(w1), m1, 1),
        ControlGuardDecision::RejectStaleSequence {
            latest: 2,
            actual: 1
        }
    );

    let m2 = ime_guard.sync_focus(Some(w2));
    assert!(m2 > m1);
    assert_eq!(
        ime_guard.validate_inbound(Some(w2), m1, 10),
        ControlGuardDecision::RejectStaleMountInstance {
            expected: m2,
            actual: m1
        }
    );

    ime_guard.invalidate_session();
    assert_eq!(
        ime_guard.validate_inbound(None, m2, 11),
        ControlGuardDecision::RejectUnmounted
    );
}
