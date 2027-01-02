use ironside_core::geometry::Size;
use ironside_core::viewport::ViewportClass;
use ironside_render_gpu::{GpuRenderer, SharedFontRegistry};
use ironside_render_software::SoftwareRenderer;
use ironside_testing::{
    EMBEDDED_TEST_FONT_TTF, GoldenPolicy, HarnessConfig, Locator, TestHarness, compare_rgba,
};
use ironside_ui::gallery::{GalleryApp, GallerySection};

#[test]
fn ironside_gallery_renders_all_sections_non_blank_golden_deterministic_and_zero_wcag_violations() {
    SharedFontRegistry::global().register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    let mut sw = SoftwareRenderer::new();
    sw.register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    let mut gpu = GpuRenderer::new_headless().expect("headless Metal/wgpu adapter available");

    for section in GallerySection::ALL {
        let app = GalleryApp::new();
        app.state.active_section.set(section.id().to_string());
        let cfg = HarnessConfig::desktop(960.0, 640.0);
        let h1 = TestHarness::mount_with_config(app.clone(), cfg.clone());
        let h2 = TestHarness::mount_with_config(app, cfg);

        // Zero WCAG 2.2 AA violations on every gallery page!
        h1.assert_wcag_aa_compliant(false);

        let scene1 = h1.scene();
        let scene2 = h2.scene();
        assert!(
            scene1.draw_calls.len() >= 4,
            "section {:?} produced too few draw calls",
            section
        );

        // Software renderer: non-blank + strict Exact Match determinism.
        let sw1 = sw
            .render_to_rgba(&scene1, Size::new(960.0, 640.0), 1.0)
            .expect("software render 1");
        let sw2 = sw
            .render_to_rgba(&scene2, Size::new(960.0, 640.0), 1.0)
            .expect("software render 2");
        let non_zero = sw1
            .pixels
            .chunks_exact(4)
            .filter(|p| p[3] > 0 && (p[0] > 0 || p[1] > 0 || p[2] > 0))
            .count();
        assert!(
            non_zero > 50_000,
            "section {:?} software frame appears blank ({non_zero} painted pixels)",
            section
        );
        let sw_diff = compare_rgba(
            sw1.width,
            sw1.height,
            &sw1.pixels,
            &sw2.pixels,
            GoldenPolicy::Exact,
        );
        assert!(
            sw_diff.passed,
            "section {:?} software golden mismatch: {sw_diff:?}",
            section
        );

        // GPU renderer: perceptual cross-driver golden pass.
        let gpu1 = gpu
            .render_to_rgba(&scene1, Size::new(960.0, 640.0), 1.0)
            .expect("gpu render 1");
        let gpu2 = gpu
            .render_to_rgba(&scene2, Size::new(960.0, 640.0), 1.0)
            .expect("gpu render 2");
        let gpu_diff = compare_rgba(
            gpu1.width,
            gpu1.height,
            &gpu1.pixels,
            &gpu2.pixels,
            GoldenPolicy::gpu_cross_driver(),
        );
        assert!(
            gpu_diff.passed,
            "section {:?} GPU golden mismatch: {gpu_diff:?}",
            section
        );
    }
}

#[test]
fn ironside_gallery_live_toggles_switch_theme_rtl_scale_contrast_motion_and_viewport_cleanly() {
    let app = GalleryApp::new();
    let mut h = TestHarness::mount_with_config(app.clone(), HarnessConfig::desktop(1024.0, 700.0));

    h.click(Locator::key("gallery/toggle_theme")).unwrap();
    assert!(!app.state.dark_mode.get());
    h.click(Locator::key("gallery/toggle_rtl")).unwrap();
    assert!(app.state.rtl_mode.get());
    h.click(Locator::key("gallery/cycle_scale")).unwrap();
    assert!((app.state.font_scale.get() - 1.5).abs() < 1e-4);
    h.click(Locator::key("gallery/toggle_hc")).unwrap();
    assert!(app.state.high_contrast.get());
    h.click(Locator::key("gallery/toggle_motion")).unwrap();
    assert!(app.state.reduced_motion.get());
    h.click(Locator::key("gallery/cycle_viewport")).unwrap();
    assert_eq!(app.state.simulated_class.get(), ViewportClass::Large);

    h.assert_wcag_aa_compliant(false);
}
