//! End-to-end regression tests for Live Preview per-session `NativeControlGuard` reconciliation
//! and `PreviewInputEvent::NativeControl` wire preservation of `mount_instance_id` /
//! `event_sequence` / `sync_revision` (ADR-0053 / ADR-0054).

#![cfg(all(feature = "debug", feature = "app-controller"))]

use std::cell::Cell;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::native_control::{
    NativeControlEvent, NativeControlEventEnvelope, NativeControlKind,
};
use ironside_core::style::{Color, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_core::viewport::TargetPlatform;
use ironside_devtools::preview::PreviewInputEvent;
use ironside_reactivity::{Signal, signal};
use ironside_ui::{MultiViewportPreviewRunner, RemoteViewportSpec};
use ironside_widget::TextInput;

struct NativeNotePreviewApp {
    editor: Signal<TextEditor>,
}

impl Component for NativeNotePreviewApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::component(
            TextInput::new(self.editor)
                .placeholder("Type note")
                .native(),
        )])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width_percent: Some(100.0),
            height_percent: Some(100.0),
            background_color: Some(Color::rgb(248, 249, 252)),
            ..Style::empty()
        })
    }
}

fn ios_viewport() -> RemoteViewportSpec {
    RemoteViewportSpec {
        logical_width: 390.0,
        logical_height: 844.0,
        scale_factor: 3.0,
        safe_area: [59.0, 0.0, 34.0, 0.0],
        target_platform: TargetPlatform::Ios,
        dark_mode: false,
        font_scale: 1.0,
        reduce_motion: false,
    }
}

fn text_value(kind: &NativeControlKind) -> &str {
    match kind {
        NativeControlKind::TextInput { value, .. } => value.as_str(),
        other => panic!("expected TextInput native control, got {other:?}"),
    }
}

thread_local! {
    static CAPTURED_EDITOR: Cell<Option<Signal<TextEditor>>> = const { Cell::new(None) };
}

#[test]
fn live_preview_preserves_native_control_guard_envelope_acks_sequence_and_accepts_agent_updates() {
    CAPTURED_EDITOR.with(|c| c.set(None));

    let mut runner = MultiViewportPreviewRunner::with_component_factory(|| {
        let ed = signal(TextEditor::with_text("initial"));
        CAPTURED_EDITOR.with(|c| c.set(Some(ed)));
        NativeNotePreviewApp { editor: ed }
    });

    // 1. Initial frame exports authoritative non-zero mount_instance_id & sync_revision.
    let f0 = runner
        .attach_session(1, ios_viewport())
        .expect("attach iOS preview session");
    assert_eq!(f0.native_controls.len(), 1);
    let snap0 = &f0.native_controls[0];
    let wid = snap0.id;
    let mount_id = snap0.descriptor.mount_instance_id;
    let sync_rev0 = snap0.descriptor.sync_revision;
    assert!(mount_id >= 1, "mount_instance_id must be non-zero");
    assert!(sync_rev0 >= 1, "sync_revision must be non-zero");
    assert_eq!(snap0.descriptor.event_sequence, 0);
    assert_eq!(text_value(&snap0.descriptor.kind), "initial");

    // 2. Wire JSON round-trip preserves mount_instance_id & event_sequence inside PreviewInputEvent.
    let wire_json = format!(
        r#"{{"type":"native_control","event":{{"event":"text_changed","widget_id":{wid},"value":"local edit","revision":1,"mount_instance_id":{mount_id},"event_sequence":1}}}}"#
    );
    let parsed: PreviewInputEvent =
        serde_json::from_str(&wire_json).expect("deserialize guarded PreviewInputEvent");
    let envelope = match parsed {
        PreviewInputEvent::NativeControl { event } => event,
        other => panic!("expected NativeControl, got {other:?}"),
    };
    assert_eq!(envelope.mount_instance_id, mount_id);
    assert_eq!(envelope.event_sequence, 1);

    // 3. Dispatching the valid local edit is accepted and echoed in the next rendered frame.
    assert!(runner.dispatch_native_control_envelope(1, envelope));
    let f1 = runner
        .render_session(1, true)
        .expect("render after local edit");
    let snap1 = &f1.native_controls[0];
    assert_eq!(snap1.descriptor.mount_instance_id, mount_id);
    assert_eq!(
        snap1.descriptor.event_sequence, 1,
        "server must echo acknowledged event_sequence so iOS unlocks hasUnackedLocalEdit"
    );
    assert_eq!(text_value(&snap1.descriptor.kind), "local edit");

    // 4. Stale mount_instance_id and older/duplicate event_sequence are rejected.
    let stale_mount = NativeControlEventEnvelope::new(
        NativeControlEvent::TextChanged {
            widget_id: WidgetId::new(wid),
            value: "stale mount".to_string(),
            revision: 2,
        },
        mount_id + 99,
        2,
    );
    assert!(!runner.dispatch_native_control_envelope(1, stale_mount));

    let stale_seq = NativeControlEventEnvelope::new(
        NativeControlEvent::TextChanged {
            widget_id: WidgetId::new(wid),
            value: "stale seq".to_string(),
            revision: 1,
        },
        mount_id,
        1,
    );
    assert!(!runner.dispatch_native_control_envelope(1, stale_seq));

    // 5. External / AI Agent update after acknowledgement bumps sync_revision while preserving
    //    acked event_sequence == 1, so iOS does not stay locked in hasUnackedLocalEdit.
    let ed = CAPTURED_EDITOR
        .with(Cell::get)
        .expect("captured editor signal");
    ed.set(TextEditor::with_text("agent update"));
    let f2 = runner
        .render_session(1, true)
        .expect("render after external agent update");
    let snap2 = &f2.native_controls[0];
    assert_eq!(snap2.descriptor.mount_instance_id, mount_id);
    assert_eq!(snap2.descriptor.event_sequence, 1);
    assert!(
        snap2.descriptor.sync_revision > snap1.descriptor.sync_revision,
        "external agent mutation must bump sync_revision ({} > {})",
        snap2.descriptor.sync_revision,
        snap1.descriptor.sync_revision
    );
    assert_eq!(text_value(&snap2.descriptor.kind), "agent update");
}
