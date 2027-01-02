use ironside_core::native_control::{
    KeyboardKind, NativeControlEvent, NativeControlKind, ReturnKeyKind,
};
use ironside_core::scene::DrawCall;
use ironside_engine::layout::SceneBuilder;
use ironside_platform::{MockNativeViewHost, NativeHostCall, NativeIslandManager};
use ironside_reactivity::Signal;
use ironside_widget::SimpleDate;

use super::{AllSixForm, collect_platform_states, make_editor, mount_headless};

#[test]
fn six_controls_opt_in_native_vs_gpu_and_bidirectional_event_roundtrip() {
    let email = make_editor("init@ironside.dev");
    let submitted = Signal::new(String::new());
    let password = make_editor("s3cr3t");
    let amount = Signal::new(30.0);
    let notes = make_editor("first line");
    let date = Signal::new(SimpleDate::new(2026, 12, 25));
    let category = Signal::new("reading".to_string());
    let remind = Signal::new(true);

    // Without `.native()`: zero native islands exported; GPU scene renders primitives.
    let gpu_ctrl = mount_headless(
        AllSixForm {
            use_native: false,
            email,
            submitted,
            password,
            amount,
            notes,
            date,
            category,
            remind,
        },
        400,
        600,
        1.0,
    );
    assert!(gpu_ctrl.collect_native_controls().is_empty());
    let gpu_scene = SceneBuilder::build_for_runtime(
        gpu_ctrl.app().unwrap().runtime(),
        gpu_ctrl.app().unwrap().layout(),
    )
    .expect("gpu scene");
    assert!(
        gpu_scene
            .draw_calls
            .iter()
            .any(|c| matches!(c, DrawCall::Rectangle { .. }))
            && gpu_scene
                .draw_calls
                .iter()
                .any(|c| matches!(c, DrawCall::Text { .. }))
    );

    // With `.native()`: all 6 control kinds + KeyboardKind::Password exported with Taffy rects.
    let mut native_ctrl = mount_headless(
        AllSixForm {
            use_native: true,
            email,
            submitted,
            password,
            amount,
            notes,
            date,
            category,
            remind,
        },
        400,
        600,
        1.0,
    );
    let exported = native_ctrl.collect_native_controls();
    assert_eq!(exported.len(), 7);
    assert!(exported.iter().all(|c| {
        c.visible && c.width > 0.0 && c.height > 0.0 && c.descriptor.corner_radius > 0.0
    }));

    let email_id = exported
        .iter()
        .find(|c| {
            matches!(
                c.descriptor.kind,
                NativeControlKind::TextInput {
                    keyboard: KeyboardKind::Email,
                    return_key: ReturnKeyKind::Send,
                    ..
                }
            )
        })
        .expect("email TextInput")
        .id;
    assert!(exported.iter().any(|c| matches!(
        c.descriptor.kind,
        NativeControlKind::TextInput {
            keyboard: KeyboardKind::Password,
            ..
        }
    )));
    let find_id = |tag: &str| {
        exported
            .iter()
            .find(|c| c.descriptor.kind.discriminant_name() == tag)
            .unwrap_or_else(|| panic!("missing {tag}"))
            .id
    };
    let (num_id, area_id, date_id, select_id, switch_id) = (
        find_id("number_input"),
        find_id("text_area"),
        find_id("date_picker"),
        find_id("select"),
        find_id("switch"),
    );

    for json in [
        format!(
            r#"{{"event":"text_changed","widget_id":{email_id},"value":"ada@ironside.dev","revision":1}}"#
        ),
        format!(r#"{{"event":"submitted","widget_id":{email_id},"value":"ada@ironside.dev"}}"#),
        format!(r#"{{"event":"number_changed","widget_id":{num_id},"value":999.0,"revision":1}}"#),
        format!(
            r#"{{"event":"text_changed","widget_id":{area_id},"value":"Line 1\nLine 2","revision":1}}"#
        ),
        format!(
            r#"{{"event":"date_changed","widget_id":{date_id},"year":2027,"month":1,"day":15,"revision":1}}"#
        ),
        format!(
            r#"{{"event":"selection_changed","widget_id":{select_id},"value":"music","revision":1}}"#
        ),
        format!(
            r#"{{"event":"switch_toggled","widget_id":{switch_id},"checked":false,"revision":1}}"#
        ),
    ] {
        assert!(native_ctrl.dispatch_native_control_event_json(&json));
    }

    assert_eq!(email.get().text, "ada@ironside.dev");
    assert_eq!(submitted.get(), "ada@ironside.dev");
    assert!((amount.get() - 240.0).abs() < 1e-6);
    assert_eq!(notes.get().text, "Line 1\nLine 2");
    assert_eq!(date.get(), SimpleDate::new(2027, 1, 15));
    assert_eq!(category.get(), "music");
    assert!(!remind.get());
}

#[test]
fn sync_revision_echo_suppression_and_external_agent_update_with_real_widgets() {
    let email = make_editor("start");
    let amount = Signal::new(30.0);
    let remind = Signal::new(true);
    let mut ctrl = mount_headless(
        AllSixForm {
            use_native: true,
            email,
            submitted: Signal::new(String::new()),
            password: make_editor("pw"),
            amount,
            notes: make_editor("notes"),
            date: Signal::new(SimpleDate::new(2026, 12, 25)),
            category: Signal::new("reading".to_string()),
            remind,
        },
        400,
        600,
        1.0,
    );

    let mut mgr = NativeIslandManager::new(MockNativeViewHost::new());
    let initial = collect_platform_states(&ctrl);
    mgr.sync_controls(&initial, false, &[]).expect("mount");
    assert_eq!(mgr.live_control_count(), 7);
    mgr.host_mut().clear_calls();

    // Native user edit -> manager mirrors + Rust Signal updates -> next sync emits 0 calls.
    let email_id = initial[0].id;
    mgr.host_mut()
        .push_control_event(NativeControlEvent::Focused {
            widget_id: email_id,
        });
    mgr.host_mut()
        .push_control_event(NativeControlEvent::TextChanged {
            widget_id: email_id,
            value: "typed-by-human".into(),
            revision: 2,
        });
    for ev in mgr.process_control_events() {
        let json = serde_json::to_string(&ev).expect("json");
        assert!(ctrl.dispatch_native_control_event_json(&json));
    }
    assert_eq!(email.get().text, "typed-by-human");
    let _ = ctrl.render_frame();
    mgr.sync_controls(&collect_platform_states(&ctrl), false, &[])
        .expect("echo suppressed");
    assert!(mgr.host().calls().is_empty());

    // External / AI Agent writes directly to Rust Signals -> bumps monotonic sync_revision.
    amount.set(90.0);
    remind.set(false);
    let _ = ctrl.sync_if_dirty();
    let _ = ctrl.render_frame();
    mgr.sync_controls(&collect_platform_states(&ctrl), false, &[])
        .expect("agent sync");
    assert_eq!(mgr.host().calls().len(), 2);
    assert!(mgr.host().calls().iter().all(|c| matches!(
        c,
        NativeHostCall::UpsertControl { state } if state.descriptor.sync_revision >= 2
    )));
}
