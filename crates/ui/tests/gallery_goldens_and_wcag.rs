use ironside_core::geometry::Size;
use ironside_core::viewport::ViewportClass;
use ironside_engine::layout::SceneBuilder;
use ironside_render_gpu::GpuRenderer;
use ironside_render_software::SoftwareRenderer;
use ironside_render_terminal::TerminalRenderer;
use ironside_ui::gallery::{GalleryApp, GallerySection, GalleryState};
use ironside_ui::{DesktopApp, Renderer};
use ironside_widget::{ThemeMode, set_accessibility_preferences, set_theme_mode};

#[test]
fn ironside_gallery_all_sections_render_deterministically_across_backends_and_pass_wcag() {
    let mut sw = SoftwareRenderer::new();
    let mut gpu = GpuRenderer::new_headless().expect("headless GPU adapter");
    let size = Size::new(1024.0, 768.0);

    for &section in GallerySection::ALL {
        for dark in [true, false] {
            let make_state = || {
                let st = GalleryState::new();
                st.active_section.set(section.id().to_string());
                st.dark_mode.set(dark);
                if section == GallerySection::FormsAndInputs && !dark {
                    st.rtl_mode.set(true);
                    st.font_scale.set(1.5);
                    st.high_contrast.set(true);
                    st.reduced_motion.set(true);
                }
                st
            };

            let app1 = DesktopApp::new(GalleryApp::with_state(make_state()), size, 1.0);
            let app2 = DesktopApp::new(GalleryApp::with_state(make_state()), size, 1.0);

            let scene1 =
                SceneBuilder::build_for_runtime(app1.runtime(), app1.layout()).expect("scene1");
            let scene2 =
                SceneBuilder::build_for_runtime(app2.runtime(), app2.layout()).expect("scene2");

            // 1. Software backend: strict byte-for-byte determinism & non-blank output.
            let sw1 = sw.render_to_rgba(&scene1, size, 1.0).expect("sw1");
            let sw2 = sw.render_to_rgba(&scene2, size, 1.0).expect("sw2");
            assert_eq!(
                sw1.pixels,
                sw2.pixels,
                "gallery `{}` (dark={dark}) software render must be deterministic",
                section.id()
            );
            assert!(sw1.pixels.iter().any(|&b| b != 0));

            // 2. Headless GPU backend: non-blank deterministic dimensions.
            let gpu1 = gpu.render_to_rgba(&scene1, size, 1.0).expect("gpu1");
            let gpu2 = gpu.render_to_rgba(&scene2, size, 1.0).expect("gpu2");
            assert_eq!((gpu1.width, gpu1.height), (gpu2.width, gpu2.height));
            assert!(gpu1.pixels.iter().any(|&b| b != 0));

            // 3. Terminal backend: exact text snapshot determinism.
            let mut term1 = TerminalRenderer::new(100, 32);
            let mut term2 = TerminalRenderer::new(100, 32);
            term1.render(&scene1);
            term2.render(&scene2);
            assert_eq!(
                term1.buffer().to_plain_text(),
                term2.buffer().to_plain_text()
            );

            // 4. Offline WCAG 2.2 AA compliance audit under `--features debug`.
            #[cfg(feature = "debug")]
            {
                let wcag = ironside_devtools::WcagAuditor::audit(
                    app1.runtime().widget_tree().expect("tree"),
                    app1.runtime(),
                    app1.layout(),
                    false,
                );
                assert!(
                    wcag.is_compliant(),
                    "gallery `{}` (dark={dark}) reported WCAG 2.2 AA violations: {:?}",
                    section.id(),
                    wcag.violations
                );
            }
        }
    }

    // Verify all 4 ViewportClass simulations render cleanly without panicking.
    for class in [
        ViewportClass::Compact,
        ViewportClass::Medium,
        ViewportClass::Expanded,
        ViewportClass::Large,
    ] {
        let st = GalleryState::new();
        st.simulated_class.set(class);
        let app = DesktopApp::new(GalleryApp::with_state(st), size, 1.0);
        let scene = SceneBuilder::build_for_runtime(app.runtime(), app.layout()).expect("scene");
        let px = sw.render_to_rgba(&scene, size, 1.0).expect("sw viewport");
        assert!(px.pixels.iter().any(|&b| b != 0));
    }

    set_theme_mode(ThemeMode::Dark);
    set_accessibility_preferences(Default::default());
}
