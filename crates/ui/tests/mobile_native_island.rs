use ironside_core::agent::Actor;
use ironside_core::geometry::{Insets, Rect};
use ironside_core::native_island::{
    IslandFocusDirective, IslandOcclusionRect, MobileIslandCommand, MobileIslandEvent,
    MobileIslandSpec,
};
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_kernel::AgentKernel;
use ironside_platform::MobileNativeIslandCoordinator;
use ironside_ui::todo_app::TodoKernelApp;

#[test]
fn mobile_island_handoff_releases_kernel_edit_lease_and_respects_approval_occlusion() {
    let mut kernel = AgentKernel::mount(TodoKernelApp::new()).unwrap();
    let human = Actor::human("mobile-user");
    let target = SemanticKey::new("todo/input").unwrap();
    kernel
        .acquire_edit_lease(target.clone(), human.clone(), 60)
        .unwrap();
    assert_eq!(kernel.active_leases().len(), 1);

    let mut islands = MobileNativeIslandCoordinator::new();
    let map_id = WidgetId::new(100);
    let mut spec = MobileIslandSpec::overlay(map_id, "map", Rect::new(0.0, 88.0, 390.0, 320.0));
    spec.safe_area = Insets::new(59.0, 0.0, 34.0, 0.0);
    spec.scale_factor = 3.0;
    spec.corner_radius = 16.0;

    let (rejected, _) = islands.sync(&[spec.clone()], false, &[]);
    assert!(rejected.is_empty());
    let _ = islands.drain_commands();

    // Entering the native island triggers GPU focus + EditLease release on the kernel.
    let dir = islands.handle_event(MobileIslandEvent::TouchEntered { id: map_id });
    assert_eq!(
        dir,
        IslandFocusDirective::ReleaseGpuFocusAndEditLease { island_id: map_id }
    );
    if matches!(
        dir,
        IslandFocusDirective::ReleaseGpuFocusAndEditLease { .. }
    ) {
        assert!(kernel.release_edit_lease(&target, &human));
    }
    assert!(kernel.active_leases().is_empty());

    // Approval dialog occludes OverlayHost island and blurs native focus.
    let approval_occ = vec![IslandOcclusionRect {
        rect: Rect::new(30.0, 200.0, 330.0, 220.0),
        is_modal: true,
        reason: "approval".to_string(),
    }];
    let (_, occ_dir) = islands.sync(&[spec], true, &approval_occ);
    assert_eq!(
        occ_dir,
        IslandFocusDirective::BlurNativeIsland { island_id: map_id }
    );
    let cmds = islands.drain_commands();
    assert!(cmds.iter().any(|c| matches!(
        c,
        MobileIslandCommand::SetOcclusion { id, occluded: true, .. } if *id == map_id
    )));

    // Backgrounding suspends and hides all islands with zero leaked focus.
    let _ = islands.on_background();
    assert!(islands.focused_island().is_none());
    islands.unmount_all();
    assert_eq!(islands.live_count(), 0);
}

#[test]
fn texture_backed_island_stays_composed_under_popovers_and_gpu_touch_blurs_overlay() {
    let mut islands = MobileNativeIslandCoordinator::new();
    let cam_id = WidgetId::new(201);
    let map_id = WidgetId::new(202);
    let bad_webview = WidgetId::new(203);

    let cam = MobileIslandSpec::texture_backed(
        cam_id,
        "camera_preview",
        Rect::new(16.0, 120.0, 340.0, 220.0),
        7001,
    );
    let map = MobileIslandSpec::overlay(map_id, "map", Rect::new(16.0, 360.0, 340.0, 220.0));
    let webview =
        MobileIslandSpec::overlay(bad_webview, "WKWebView", Rect::new(0.0, 0.0, 100.0, 100.0));

    let (rejected, _) = islands.sync(&[cam.clone(), map.clone(), webview], false, &[]);
    assert_eq!(rejected, vec![bad_webview]);
    assert_eq!(islands.live_count(), 2);
    let mount_cmds = islands.drain_commands();
    assert!(mount_cmds.iter().any(|c| matches!(
        c,
        MobileIslandCommand::AttachExternalTexture { id, texture_handle_id: 7001 } if *id == cam_id
    )));

    // Non-modal popover intersects both: OverlayHost map hides, TextureBacked camera stays visible.
    let popover = vec![IslandOcclusionRect {
        rect: Rect::new(40.0, 180.0, 280.0, 260.0),
        is_modal: false,
        reason: "dropdown_menu".to_string(),
    }];
    let _ = islands.sync(&[cam.clone(), map.clone()], false, &popover);
    let occ_cmds = islands.drain_commands();
    assert!(occ_cmds.iter().any(|c| matches!(
        c,
        MobileIslandCommand::SetVisible { id, visible: false } if *id == map_id
    )));
    assert!(!occ_cmds.iter().any(|c| matches!(
        c,
        MobileIslandCommand::SetVisible { id, visible: false } if *id == cam_id
    )));

    // Dismissing popover restores OverlayHost map; tapping outside on GPU blurs native focus.
    let _ = islands.sync(&[cam, map], false, &[]);
    let _ = islands.drain_commands();
    let _ = islands.handle_event(MobileIslandEvent::Focused { id: map_id });
    assert_eq!(islands.focused_island(), Some(map_id));
    assert_eq!(
        islands.on_gpu_surface_touch(),
        IslandFocusDirective::BlurNativeIsland { island_id: map_id }
    );
    assert!(islands.should_route_input_to_gpu());
}
