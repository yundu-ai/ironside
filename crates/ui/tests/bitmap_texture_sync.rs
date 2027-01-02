#![cfg(feature = "bitmap")]

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::ImageId;
use ironside_core::style::Style;
use ironside_ui::{BitmapTextureRegistry, DesktopApp, GpuRenderer, decode_bitmap};
use ironside_widget::UiTestHarness;

const RED_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 132,
    25, 96, 12, 0, 71, 202, 7, 249, 103, 89, 110, 183, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

const GREEN_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 96, 248, 15, 133, 48, 6, 0,
    67, 206, 7, 249, 247, 162, 226, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

struct ImageBanner {
    image_id: ImageId,
}

impl Component for ImageBanner {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::image_with_alt(self.image_id, "QR Code").with_style(Style {
            width: Some(64.0),
            height: Some(64.0),
            ..Style::default()
        })
    }
}

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} actual={actual:?} expected={expected:?}"
        );
    }
}

#[test]
fn desktop_app_syncs_decoded_bitmaps_to_gpu_and_handles_replace_rebuild_and_remove() {
    let registry = BitmapTextureRegistry::new();
    let red = decode_bitmap(RED_PNG_2X2).expect("decode red PNG");
    let green = decode_bitmap(GREEN_PNG_2X2).expect("decode green PNG");
    let image_id = registry.insert(red);

    let size = Size::new(64.0, 64.0);
    let mut app = DesktopApp::new(ImageBanner { image_id }, size, 1.0);
    app.set_bitmap_registry(registry.clone());
    assert!(app.has_pending_bitmap_sync());

    let mut gpu = GpuRenderer::new_headless().expect("headless GPU adapter");
    assert_eq!(app.sync_gpu_textures(&mut gpu, false).unwrap(), 1);
    assert!(!app.has_pending_bitmap_sync());

    let scene = app.take_scene_if_needed().expect("initial scene");
    let frame1 = gpu.render_to_rgba(&scene, size, 1.0).expect("render red");
    assert_rgba_near(frame1.pixel(32, 32), [255, 0, 0, 255], 2, "red PNG");

    // In-place replace updates GPU texture on next sync.
    registry.replace(image_id, green).unwrap();
    assert!(app.has_pending_bitmap_sync());
    assert_eq!(app.sync_gpu_textures(&mut gpu, false).unwrap(), 1);
    app.request_redraw();
    let scene2 = app.take_scene_if_needed().expect("updated scene");
    let frame2 = gpu
        .render_to_rgba(&scene2, size, 1.0)
        .expect("render green");
    assert_rgba_near(frame2.pixel(32, 32), [0, 255, 0, 255], 2, "green PNG");

    // Simulate GPU surface rebuild clearing external textures; reupload_all restores it.
    gpu.clear_rgba_textures();
    assert_eq!(gpu.texture_cache_stats().0, 0);
    assert_eq!(app.sync_gpu_textures(&mut gpu, true).unwrap(), 1);
    assert_eq!(gpu.texture_cache_stats().0, 1);
    let frame3 = gpu
        .render_to_rgba(&scene2, size, 1.0)
        .expect("re-rendered green");
    assert_rgba_near(frame3.pixel(32, 32), [0, 255, 0, 255], 2, "re-uploaded PNG");

    // Removal evicts texture from GPU cache.
    assert!(registry.remove(image_id));
    assert_eq!(app.sync_gpu_textures(&mut gpu, false).unwrap(), 1);
    assert_eq!(gpu.texture_cache_stats().0, 0);
    // Switching to an empty registry evicts previously uploaded textures instead of leaking them.
    let extra_id = registry.insert(decode_bitmap(RED_PNG_2X2).unwrap());
    assert_eq!(app.sync_gpu_textures(&mut gpu, false).unwrap(), 1);
    assert_eq!(gpu.texture_cache_stats().0, 1);
    let _ = extra_id;
    app.set_bitmap_registry(BitmapTextureRegistry::new());
    assert_eq!(app.sync_gpu_textures(&mut gpu, false).unwrap(), 1);
    assert_eq!(gpu.texture_cache_stats().0, 0);
}

#[test]
fn ui_test_harness_observes_image_id_and_alt_text() {
    let registry = BitmapTextureRegistry::new();
    let image_id = registry.insert(decode_bitmap(RED_PNG_2X2).unwrap());
    let harness = UiTestHarness::mount(ImageBanner { image_id }, Size::new(64.0, 64.0));
    assert_eq!(
        harness.rendered_images(),
        vec![(image_id, Some("QR Code".to_string()))]
    );
}
