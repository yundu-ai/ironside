//! Integration tests for Ticket 07: opt-in `preview-client` C-FFI rendering seam.

use std::sync::Arc;

use ironside_core::geometry::Rect;
use ironside_core::scene::{Color, DrawCall, ImageId, RenderScene};
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_ui::AppController;
use ironside_ui::mobile_bridge::preview_client::{
    ironside_preview_register_vector_json, ironside_preview_render_scene_json,
    ironside_preview_upload_image_rgba,
};
use ironside_ui::mobile_bridge::{IronsideAppHandle, ironside_app_destroy};
use serde_json::json;

#[test]
#[allow(unsafe_code)]
fn preview_client_ffi_hydrates_vectors_uploads_rgba_and_renders_scene() {
    let mut controller = AppController::new();
    controller.start(ironside_core::component::VoidComponent);
    controller
        .attach_headless_or_software_fallback(390, 844, 2.0, false)
        .expect("attach headless gpu or software fallback");
    let handle = IronsideAppHandle::from_controller(controller);
    assert!(!handle.is_null());

    // 1. Upload remote RGBA image asset.
    let rgba = vec![255u8; 4 * 4 * 4];
    let rc_img =
        unsafe { ironside_preview_upload_image_rgba(handle, 501, 4, 4, rgba.as_ptr(), rgba.len()) };
    assert_eq!(rc_img, 0);

    // 2. Register cached VectorGraphicData under content hash.
    let vec_data = VectorGraphicData {
        title: "star".to_string(),
        description: None,
        view_box: [0.0, 0.0, 24.0, 24.0],
        primitives: vec![VectorPrimitive::Circle {
            cx: 12.0,
            cy: 12.0,
            r: 8.0,
            fill: Some(VectorColor::Fixed(Color::rgb(255, 200, 0))),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    };
    let vec_json = serde_json::to_vec(&vec_data).unwrap();
    let hash = 0x1234_5678_9abc_def0u64;
    let rc_vec =
        unsafe { ironside_preview_register_vector_json(hash, vec_json.as_ptr(), vec_json.len()) };
    assert_eq!(rc_vec, 0);

    // 3. Submit a stripped RenderScene with vector_refs referencing the cached hash.
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 390.0, 844.0),
        color: Color::rgb(18, 20, 26),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(16.0, 16.0, 32.0, 32.0),
        image_id: ImageId::new(501),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(64.0, 16.0, 24.0, 24.0),
        data: Arc::new(VectorGraphicData {
            title: String::new(),
            description: None,
            view_box: [0.0, 0.0, 0.0, 0.0],
            primitives: Vec::new(),
        }),
        current_color: Color::rgb(255, 255, 255),
    });

    let wrapped = json!({
        "scene": scene,
        "vector_refs": [[2, hash]],
    });
    let payload = serde_json::to_vec(&wrapped).unwrap();
    let rc_render =
        unsafe { ironside_preview_render_scene_json(handle, payload.as_ptr(), payload.len()) };
    assert_eq!(rc_render, 0);

    // Invalid JSON returns -1 cleanly without crashing.
    let bad = b"{not-json";
    let rc_bad = unsafe { ironside_preview_render_scene_json(handle, bad.as_ptr(), bad.len()) };
    assert_eq!(rc_bad, -1);

    unsafe { ironside_app_destroy(handle) };
}

#[test]
fn ios_debug_enables_preview_client_while_release_and_experimental_platforms_fail_loud() {
    use std::path::Path;

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");

    let ios_vc =
        std::fs::read_to_string(root.join("platform-shells/ios/IronsideViewController.swift"))
            .expect("read IronsideViewController.swift");
    assert!(
        ios_vc.contains("ironside_preview_render_scene_json"),
        "iOS view controller must wire real preview-client render FFI"
    );
    assert!(
        !ios_vc.contains("let rc: Int32 = 0"),
        "iOS view controller must not fake rc == 0 when IRONSIDE_PREVIEW_CLIENT is disabled"
    );
    assert!(
        ios_vc.contains("renderer_capability_missing"),
        "iOS view controller must fail-loud without IRONSIDE_PREVIEW_CLIENT"
    );

    let ios_preview =
        std::fs::read_to_string(root.join("platform-shells/ios/IronsidePreviewHost.swift"))
            .expect("read IronsidePreviewHost.swift");
    assert!(ios_preview.contains("\"supports_remote_scene\": supportsRemoteScene"));
    assert!(ios_preview.contains("#if IRONSIDE_PREVIEW_CLIENT"));

    let project_yml =
        std::fs::read_to_string(root.join("platform-shells/ios/project.yml")).expect("project.yml");
    assert!(project_yml.contains("DEBUG IRONSIDE_PREVIEW_CLIENT"));

    let pbxproj = std::fs::read_to_string(
        root.join("platform-shells/ios/IronsideDemoApp.xcodeproj/project.pbxproj"),
    )
    .expect("project.pbxproj");
    assert!(pbxproj.contains("IRONSIDE_PREVIEW_CLIENT"));

    let release_plist = std::fs::read_to_string(root.join("platform-shells/ios/App/Info.plist"))
        .expect("Info.plist");
    assert!(!release_plist.contains("NSCameraUsageDescription"));
    assert!(!release_plist.contains("NSLocalNetworkUsageDescription"));
    assert!(!release_plist.contains("IRONSIDE_PREVIEW"));

    let android_host = std::fs::read_to_string(root.join(
        "platform-shells/android/app/src/debug/java/ai/yundu/ironside/IronsidePreviewHost.kt",
    ))
    .expect("IronsidePreviewHost.kt");
    assert!(android_host.contains(".put(\"supports_remote_scene\", false)"));

    let android_act =
        std::fs::read_to_string(root.join("platform-shells/android/IronsideActivity.kt"))
            .expect("IronsideActivity.kt");
    assert!(android_act.contains("renderer_capability_missing"));

    let ohos_host = std::fs::read_to_string(
        root.join("platform-shells/harmonyos/entry/src/debug/ets/IronsidePreviewHost.ets"),
    )
    .expect("IronsidePreviewHost.ets");
    assert!(ohos_host.contains("supports_remote_scene: false"));

    let ohos_view = std::fs::read_to_string(
        root.join("platform-shells/harmonyos/ironside/src/main/ets/IronsideHostView.ets"),
    )
    .expect("IronsideHostView.ets");
    let ohos_support = std::fs::read_to_string(
        root.join("platform-shells/harmonyos/ironside/src/main/ets/IronsideHostRuntimeSupport.ets"),
    )
    .expect("IronsideHostRuntimeSupport.ets");
    assert!(
        ohos_view.contains(
            "this.setPreviewRebuildingBanner(this.previewRelay.unsupportedSceneBanner())"
        )
    );
    assert!(ohos_support.contains("renderer_capability_missing"));
    // Fail-Loud banner must be set AFTER disconnecting so disconnect() does not clear it.
    let ohos_banner_idx = ohos_support.find("unsupportedSceneBanner").unwrap();
    let ohos_banner = &ohos_support[ohos_banner_idx..ohos_banner_idx + 260];
    assert!(
        ohos_banner.find("disconnectHandler").unwrap()
            < ohos_banner.find("renderer_capability_missing").unwrap(),
        "IronsideHostPreviewRelay.unsupportedSceneBanner must disconnect before returning Fail-Loud banner"
    );

    // iOS retains and re-renders lastPreviewFrame when async assets hydrate.
    assert!(ios_vc.contains("lastPreviewFrame"));
    assert!(ios_vc.contains("renderPreviewFrame(frame, reportMetrics: false)"));

    // iOS PreviewHostMsg::Error cancels connection and guards stale EOF callbacks.
    assert!(ios_preview.contains("self.connection === conn"));
    assert!(ios_preview.contains("case \"error\": disconnect(reason:"));

    // Android PreviewHost & PreviewClient surface errors on UI without wiping banners or no-ops.
    assert!(android_host.contains("activity.showPreviewStatusBanner(status)"));
    assert!(android_host.contains("onRebuildingStatus(reason)"));
    let android_client = std::fs::read_to_string(root.join(
        "platform-shells/android/app/src/debug/java/ai/yundu/ironside/IronsidePreviewClient.kt",
    ))
    .expect("IronsidePreviewClient.kt");
    assert!(!android_client.contains("onRenderSceneJson = { _ -> }"));
    assert!(!android_client.contains("onRebuildingStatus = { _ -> }"));
    assert!(android_client.contains("onRebuildingStatus(reason)"));

    // HarmonyOS PreviewHost & PreviewClient detach tcp before closing and preserve error banner.
    assert!(ohos_host.contains("if (this.tcp === tcp)"));
    assert!(ohos_host.contains("const closing = this.tcp;"));
    let ohos_client = std::fs::read_to_string(
        root.join("platform-shells/harmonyos/entry/src/debug/ets/IronsidePreviewClient.ets"),
    )
    .expect("IronsidePreviewClient.ets");
    assert!(ohos_client.contains("const closing = this.tcp;"));
    assert!(ohos_client.contains("this.callbacks.onRebuildingStatus(reason)"));

    // HarmonyOS buildFocusEvent and buildSubmitEvent include mount_instance_id & event_sequence.
    let ohos_store = std::fs::read_to_string(
        root.join("platform-shells/harmonyos/ironside/src/main/ets/IronsideNativeControlStore.ets"),
    )
    .expect("IronsideNativeControlStore.ets");
    assert!(ohos_store.contains("buildFocusEvent("));
    assert!(ohos_store.contains("buildSubmitEvent("));
    let focus_section = &ohos_store[ohos_store.find("buildFocusEvent(").unwrap()..];
    assert!(focus_section.contains("mount_instance_id: this.mountInstanceId(id)"));
    assert!(focus_section.contains("event_sequence: seq"));
}
