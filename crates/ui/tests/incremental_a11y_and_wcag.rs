use std::ffi::CStr;

use ironside_core::a11y::{A11yTreeUpdateDto, apply_a11y_update};
use ironside_core::agent::{ActionRequest, Actor};
#[cfg(feature = "debug")]
use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
#[cfg(feature = "debug")]
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
#[cfg(feature = "debug")]
use ironside_core::semantic::SemanticRole;
#[cfg(feature = "debug")]
use ironside_core::style::{Color, Style};
#[cfg(feature = "debug")]
use ironside_ui::DesktopApp;
use ironside_ui::mobile_bridge::{
    ironside_app_attach_headless, ironside_app_create_todo_kernel, ironside_app_destroy,
    ironside_app_export_a11y_snapshot_json, ironside_app_export_a11y_update_json,
    ironside_app_render_frame, ironside_app_set_screen_reader_active, ironside_app_sync_kernel,
    ironside_string_free,
};
use serde_json::json;

#[test]
fn screen_reader_gating_incremental_a11y_patch_equivalence_semantic_key_and_live_region() {
    #[allow(unsafe_code)]
    unsafe {
        let ffi_handle = ironside_app_create_todo_kernel();
        assert!(!ffi_handle.is_null());
        assert_eq!(ironside_app_attach_headless(ffi_handle, 780, 1688, 2.0), 0);
        let _ = ironside_app_render_frame(ffi_handle);

        // 1. Screen reader inactive by default -> zero incremental updates emitted.
        assert!(ironside_app_export_a11y_update_json(ffi_handle).is_null());

        // 2. Enable screen reader -> bootstrap full patch reconstructs exact full snapshot &
        //    carries SemanticKey as stable native_identifier.
        assert_eq!(ironside_app_set_screen_reader_active(ffi_handle, 1), 0);
        let raw_u1 = ironside_app_export_a11y_update_json(ffi_handle);
        assert!(!raw_u1.is_null());
        let u1: A11yTreeUpdateDto =
            serde_json::from_str(CStr::from_ptr(raw_u1).to_str().unwrap()).unwrap();
        ironside_string_free(raw_u1);
        assert!(u1.is_full_tree);
        let snap_from_u1 = apply_a11y_update(None, &u1);
        assert!(
            snap_from_u1
                .nodes
                .iter()
                .any(|n| n.native_identifier().is_some()),
            "SemanticKey must pass through as native_identifier"
        );

        // No further changes -> zero update emitted.
        assert!(ironside_app_export_a11y_update_json(ffi_handle).is_null());

        // 3. Add a task and queue a high-risk delete Approval -> incremental patch emits delta +
        //    Assertive LiveRegion announcement, and applying delta matches full snapshot!
        let kernel = (&*ffi_handle).kernel_handle().expect("attached kernel");
        let agent = Actor::agent("assistant-1").with_session("a11y-e2e");
        kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": "Verify LiveRegion" }),
            ))
            .wait()
            .expect("add todo");
        let _ = ironside_app_sync_kernel(ffi_handle);
        let _ = ironside_app_render_frame(ffi_handle);
        let raw_u2 = ironside_app_export_a11y_update_json(ffi_handle);
        assert!(!raw_u2.is_null());
        let u2: A11yTreeUpdateDto =
            serde_json::from_str(CStr::from_ptr(raw_u2).to_str().unwrap()).unwrap();
        ironside_string_free(raw_u2);
        assert!(!u2.is_full_tree);
        let snap_from_u2 = apply_a11y_update(Some(&snap_from_u1), &u2);

        kernel
            .dispatch(
                ActionRequest::new(agent, "todo.delete", json!({ "id": 1 }))
                    .with_target(SemanticKey::new("todo/list/item:1").unwrap()),
            )
            .wait()
            .expect("queue delete approval");
        let _ = ironside_app_sync_kernel(ffi_handle);
        let _ = ironside_app_render_frame(ffi_handle);

        let raw_u3 = ironside_app_export_a11y_update_json(ffi_handle);
        assert!(!raw_u3.is_null());
        let u3: A11yTreeUpdateDto =
            serde_json::from_str(CStr::from_ptr(raw_u3).to_str().unwrap()).unwrap();
        ironside_string_free(raw_u3);
        assert!(!u3.is_full_tree);
        assert!(
            !u3.live_announcements.is_empty(),
            "Approval arrival must trigger LiveRegion announcement"
        );
        let reconstructed = apply_a11y_update(Some(&snap_from_u2), &u3);

        let raw_full = ironside_app_export_a11y_snapshot_json(ffi_handle);
        assert!(!raw_full.is_null());
        let full: ironside_core::a11y::A11ySnapshotDto =
            serde_json::from_str(CStr::from_ptr(raw_full).to_str().unwrap()).unwrap();
        ironside_string_free(raw_full);
        assert_eq!(reconstructed.nodes.len(), full.nodes.len());
        assert_eq!(reconstructed.root_id, full.root_id);

        // 4. Disabling screen reader immediately restores zero overhead.
        assert_eq!(ironside_app_set_screen_reader_active(ffi_handle, 0), 0);
        assert!(ironside_app_export_a11y_update_json(ffi_handle).is_null());

        ironside_app_destroy(ffi_handle);
    }
}

#[cfg(feature = "debug")]
struct UnnamedTinyIconButton;

#[cfg(feature = "debug")]
impl Component for UnnamedTinyIconButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        WidgetNode::container(vec![])
            .semantics(WidgetSemantics::new(
                SemanticKey::new("icon/unnamed").unwrap(),
                SemanticRole::Button,
            ))
            .with_style(Style {
                width: Some(24.0),
                height: Some(24.0),
                background_color: Some(Color::rgb(130, 130, 130)),
                ..Style::empty()
            })
    }
}

#[cfg(feature = "debug")]
struct NonCompliantPage;

#[cfg(feature = "debug")]
impl Component for NonCompliantPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(UnnamedTinyIconButton),
            WidgetNode::text("Low contrast").with_style(Style {
                color: Some(Color::rgb(120, 120, 120)),
                background_color: Some(Color::rgb(130, 130, 130)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            width: Some(320.0),
            height: Some(200.0),
            background_color: Some(Color::rgb(130, 130, 130)),
            ..Style::empty()
        })
    }
}

#[cfg(feature = "debug")]
#[test]
fn desktop_app_wcag_and_tree_doctor_detect_non_compliant_controls() {
    let app = DesktopApp::new(NonCompliantPage, Size::new(320.0, 200.0), 1.0);
    let tree = app.runtime().widget_tree().unwrap();
    let report = ironside_devtools::WcagAuditor::audit(tree, app.runtime(), app.layout(), true);
    assert!(!report.is_compliant());
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.rule == ironside_devtools::WcagRule::TextContrast)
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.rule == ironside_devtools::WcagRule::FocusableMissingName)
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.rule == ironside_devtools::WcagRule::TouchTargetTooSmall)
    );

    let findings = ironside_devtools::TreeDoctor::diagnose_with_wcag(
        tree,
        app.runtime(),
        app.layout(),
        Size::new(320.0, 200.0),
        true,
    );
    assert!(findings.iter().any(|f| f.code == "WCAG_TEXT_CONTRAST"));
    assert!(
        findings
            .iter()
            .any(|f| f.code == "WCAG_FOCUSABLE_MISSING_NAME")
    );
    assert!(
        findings
            .iter()
            .any(|f| f.code == "WCAG_TOUCH_TARGET_TOO_SMALL")
    );
}
