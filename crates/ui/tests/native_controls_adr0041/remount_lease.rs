use ironside_core::agent::Actor;
use ironside_core::component::WidgetNode;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::Style;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_reactivity::Signal;
use ironside_ui::app_controller::AppController;
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_destroy, ironside_app_dispatch_native_control_event_json,
    ironside_app_on_background, ironside_app_sync_if_dirty,
};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config};
use ironside_widget::TextInput;
use ironside_widget::semantic_surface::{SemanticRenderMetrics, ViewOverrideRegistry};

use super::{export_controls_json, make_editor};

#[test]
fn remount_same_semantic_key_rejects_stale_mount_instance_and_sequence_and_releases_edit_lease() {
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount todo kernel");
    let kernel_handle = KernelHandle::spawn(kernel);

    let mounted = Signal::new(true);
    let editor = make_editor("初始草稿");
    let input_key = SemanticKey::new("todo/input").expect("valid semantic key");

    let mut overrides = ViewOverrideRegistry::new();
    let mounted_sig = mounted;
    let editor_sig = editor;
    let key_for_override = input_key.clone();
    overrides.register(input_key.clone(), move |_node, _vctx| {
        if mounted_sig.get() {
            WidgetNode::component(
                TextInput::new(editor_sig)
                    .semantic_key(key_for_override.clone())
                    .width(260.0)
                    .native(),
            )
        } else {
            WidgetNode::container(vec![WidgetNode::text("Unmounted")]).with_style(Style {
                width: Some(260.0),
                height: Some(36.0),
                ..Style::empty()
            })
        }
    });

    let mut ctrl = AppController::new();
    ctrl.start_with_kernel(
        kernel_handle.clone(),
        Actor::human("mobile-user").with_session("mobile"),
        SemanticRenderMetrics::mobile(),
        overrides,
    );
    ctrl.attach_headless_surface(400, 640, 1.0)
        .expect("attach headless");
    let _ = ctrl.render_frame();

    let handle = IronsideAppHandle::from_controller(ctrl);
    #[allow(unsafe_code)]
    unsafe {
        // 1. First mount exports monotonic mount_instance_id >= 1.
        let mount1_snaps = export_controls_json(handle);
        assert_eq!(mount1_snaps.len(), 1);
        let wid1 = mount1_snaps[0]["id"].as_u64().unwrap();
        let mount1_id = mount1_snaps[0]["descriptor"]["mount_instance_id"]
            .as_u64()
            .unwrap();
        assert!(mount1_id >= 1);

        // Focus + sequence 1 & 2 edits acquire real EditLease and update editor.
        let dispatch = |payload: &str| {
            ironside_app_dispatch_native_control_event_json(handle, payload.as_ptr(), payload.len())
        };
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"focused","widget_id":{wid1},"mount_instance_id":{mount1_id},"event_sequence":1}}"#
            )),
            1
        );
        assert!(
            kernel_handle
                .snapshot()
                .wait()
                .active_leases
                .iter()
                .any(|l| l.target == input_key),
            "focusing .native() control bound to SemanticKey must acquire EditLease"
        );
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid1},"value":"第一次输入","revision":2,"mount_instance_id":{mount1_id},"event_sequence":2}}"#
            )),
            1
        );
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid1},"value":"最新输入","revision":3,"mount_instance_id":{mount1_id},"event_sequence":3}}"#
            )),
            1
        );
        assert_eq!(editor.get().text, "最新输入");

        // Replaying out-of-order stale sequence (seq=2 < latest=3) is silently dropped.
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid1},"value":"迟到旧序号","revision":2,"mount_instance_id":{mount1_id},"event_sequence":2}}"#
            )),
            0
        );
        assert_eq!(editor.get().text, "最新输入");

        // Export acknowledges latest accepted event_sequence == 3.
        let acked = export_controls_json(handle);
        assert_eq!(acked[0]["descriptor"]["event_sequence"].as_u64(), Some(3));

        // 2. Unmount same SemanticKey control -> retires mount1_id and releases EditLease.
        mounted.set(false);
        assert_eq!(ironside_app_sync_if_dirty(handle), 1);
        assert!(export_controls_json(handle).is_empty());
        assert!(
            kernel_handle.snapshot().wait().active_leases.is_empty(),
            "unmounting .native() control must release its EditLease"
        );

        // Late callback arriving after unmount is rejected.
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid1},"value":"卸载后回调","revision":4,"mount_instance_id":{mount1_id},"event_sequence":4}}"#
            )),
            0
        );
        assert_eq!(editor.get().text, "最新输入");

        // 3. Remount the exact same SemanticKey -> strictly incremented mount_instance_id.
        mounted.set(true);
        assert_eq!(ironside_app_sync_if_dirty(handle), 1);
        let mount2_snaps = export_controls_json(handle);
        assert_eq!(mount2_snaps.len(), 1);
        let wid2 = mount2_snaps[0]["id"].as_u64().unwrap();
        let mount2_id = mount2_snaps[0]["descriptor"]["mount_instance_id"]
            .as_u64()
            .unwrap();
        assert!(
            mount2_id > mount1_id,
            "remounting same SemanticKey must bump mount_instance_id ({mount2_id} > {mount1_id})"
        );

        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"focused","widget_id":{wid2},"mount_instance_id":{mount2_id},"event_sequence":1}}"#
            )),
            1
        );
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid2},"value":"重挂载新内容","revision":2,"mount_instance_id":{mount2_id},"event_sequence":2}}"#
            )),
            1
        );
        assert_eq!(editor.get().text, "重挂载新内容");
        assert!(
            kernel_handle
                .snapshot()
                .wait()
                .active_leases
                .iter()
                .any(|l| l.target == input_key)
        );

        // Replay stale mount1_id callbacks (even with higher event_sequence=99): MUST be dropped.
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid2},"value":"旧实例幽灵覆盖","revision":99,"mount_instance_id":{mount1_id},"event_sequence":99}}"#
            )),
            0
        );
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"blurred","widget_id":{wid2},"mount_instance_id":{mount1_id},"event_sequence":100}}"#
            )),
            0
        );
        assert_eq!(editor.get().text, "重挂载新内容");
        assert!(
            kernel_handle
                .snapshot()
                .wait()
                .active_leases
                .iter()
                .any(|l| l.target == input_key),
            "stale blur from old mount instance must not steal focus or release new EditLease"
        );

        // 4. Background transition releases EditLease and invalidates active mount_instance_id.
        assert_eq!(ironside_app_on_background(handle), 0);
        assert!(
            kernel_handle.snapshot().wait().active_leases.is_empty(),
            "backgrounding must release all active EditLeases"
        );
        assert_eq!(
            dispatch(&format!(
                r#"{{"event":"text_changed","widget_id":{wid2},"value":"后台迟到写回","revision":101,"mount_instance_id":{mount2_id},"event_sequence":101}}"#
            )),
            0
        );
        assert_eq!(editor.get().text, "重挂载新内容");

        ironside_app_destroy(handle);
    }
}
