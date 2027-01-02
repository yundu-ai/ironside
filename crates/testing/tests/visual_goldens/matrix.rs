use ironside_core::component::{Key, Modifiers};
use ironside_core::geometry::Size;
use ironside_core::style::LayoutDirection;
use ironside_testing::{
    GoldenPolicy, GoldenStore, HarnessConfig, TestHarness, compare_rgba, update_goldens_enabled,
    verify_or_update_golden, verify_or_update_text_golden,
};
use ironside_widget::{ThemeMode, set_theme_mode};

use crate::support::{
    MATRIX_HEIGHT, MATRIX_WIDTH, RENDER_LOCK, StandardControlMatrixFixture, TERMINAL_COLS,
    TERMINAL_ROWS, failure_dir, goldens_dir, new_gpu_renderer, new_software_renderer,
    pin_scene_to_embedded_font, software_baseline_policy,
};

#[test]
fn cross_backend_visual_golden_matrix_matches_persisted_baselines() {
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut gpu = new_gpu_renderer();
    let mut sw = new_software_renderer();

    let baseline_dir = goldens_dir();
    let fail_dir = failure_dir("matrix");
    let update = update_goldens_enabled();
    let sw_policy = software_baseline_policy();

    let cases: &[(&str, ThemeMode, f32, LayoutDirection, bool, f32)] = &[
        (
            "dark_1x_ltr",
            ThemeMode::Dark,
            1.0,
            LayoutDirection::Ltr,
            false,
            0.0,
        ),
        (
            "light_2x_ltr",
            ThemeMode::Light,
            2.0,
            LayoutDirection::Ltr,
            false,
            0.0,
        ),
        (
            "dark_1x_rtl_disabled",
            ThemeMode::Dark,
            1.0,
            LayoutDirection::Rtl,
            true,
            10.0,
        ),
        (
            "light_1x_safearea",
            ThemeMode::Light,
            1.0,
            LayoutDirection::Ltr,
            false,
            16.0,
        ),
    ];

    for &(name, mode, scale, dir, disabled, safe_top) in cases {
        set_theme_mode(mode);
        let cfg = HarnessConfig::desktop(MATRIX_WIDTH, MATRIX_HEIGHT).with_scale_factor(scale);
        let harness = TestHarness::mount_with_config(
            StandardControlMatrixFixture::matrix_case(dir, disabled, safe_top),
            cfg,
        );
        let mut scene = harness.scene();
        pin_scene_to_embedded_font(&mut scene);

        // 1. Software backend: compare against persisted `crates/testing/goldens/<name>_sw.rgba`.
        let sw_frame = sw
            .render_to_rgba(&scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), scale)
            .expect("software render succeeds");
        assert!(
            sw_frame.pixels.iter().any(|&b| b != 0),
            "software case `{name}` rendered blank"
        );
        let sw_case = format!("{name}_sw");
        let sw_report = verify_or_update_golden(
            GoldenStore {
                baseline_dir: &baseline_dir,
                failure_dir: &fail_dir,
                policy: sw_policy,
                update_baseline: update,
            },
            &sw_case,
            sw_frame.width,
            sw_frame.height,
            &sw_frame.pixels,
        )
        .unwrap_or_else(|err| panic!("software golden `{sw_case}` failed: {err}"));
        assert!(
            sw_report.passed,
            "software golden `{sw_case}` regressed against persisted baseline: {sw_report:?}"
        );

        // 2. GPU backend: compare against persisted `crates/testing/goldens/<name>_gpu.rgba`.
        let gpu_frame = gpu
            .render_to_rgba(&scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), scale)
            .expect("gpu render succeeds");
        assert!(
            gpu_frame.pixels.iter().any(|&b| b != 0),
            "gpu case `{name}` rendered blank"
        );
        let gpu_case = format!("{name}_gpu");
        let gpu_report = verify_or_update_golden(
            GoldenStore {
                baseline_dir: &baseline_dir,
                failure_dir: &fail_dir,
                policy: GoldenPolicy::gpu_cross_driver(),
                update_baseline: update,
            },
            &gpu_case,
            gpu_frame.width,
            gpu_frame.height,
            &gpu_frame.pixels,
        )
        .unwrap_or_else(|err| panic!("gpu golden `{gpu_case}` failed: {err}"));
        assert!(
            gpu_report.passed,
            "gpu golden `{gpu_case}` regressed against persisted baseline: {gpu_report:?}"
        );

        // 3. Terminal backend: compare against persisted `crates/testing/goldens/<name>_term.txt`.
        let term_harness = TestHarness::mount_with_config(
            StandardControlMatrixFixture::terminal_case(dir, disabled, safe_top),
            HarnessConfig::terminal(TERMINAL_COLS, TERMINAL_ROWS),
        );
        let term_frame = term_harness.render_terminal();
        let expected_btn = if disabled { "Disabled" } else { "Confirm" };
        assert!(
            term_frame.contains_text("Ironside UI") && term_frame.contains_text(expected_btn),
            "terminal case `{name}` missing title/button text:\n{}",
            term_frame.plain_text
        );
        let term_case = format!("{name}_term");
        let term_report = verify_or_update_text_golden(
            &baseline_dir,
            &fail_dir,
            &term_case,
            &term_frame.plain_text,
            update,
        )
        .unwrap_or_else(|err| panic!("terminal golden `{term_case}` failed: {err}"));
        assert!(
            term_report.passed,
            "terminal golden `{term_case}` regressed against persisted baseline: {term_report:?}"
        );
    }

    // 4. Focused interactive state matches its committed baseline and differs from unfocused dark.
    set_theme_mode(ThemeMode::Dark);
    let cfg = HarnessConfig::desktop(MATRIX_WIDTH, MATRIX_HEIGHT);
    let unfocused = TestHarness::mount_with_config(
        StandardControlMatrixFixture::matrix_case(LayoutDirection::Ltr, false, 0.0),
        cfg.clone(),
    );
    let mut focused = TestHarness::mount_with_config(
        StandardControlMatrixFixture::matrix_case(LayoutDirection::Ltr, false, 0.0),
        cfg,
    );
    let _ = focused.press_key(Key::Tab, Modifiers::default());

    let mut unf_scene = unfocused.scene();
    pin_scene_to_embedded_font(&mut unf_scene);
    let mut foc_scene = focused.scene();
    pin_scene_to_embedded_font(&mut foc_scene);

    let unf_frame = sw
        .render_to_rgba(&unf_scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), 1.0)
        .expect("unfocused software frame");
    let foc_frame = sw
        .render_to_rgba(&foc_scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), 1.0)
        .expect("focused software frame");
    let focused_report = verify_or_update_golden(
        GoldenStore {
            baseline_dir: &baseline_dir,
            failure_dir: &fail_dir,
            policy: sw_policy,
            update_baseline: update,
        },
        "focused_button_dark_sw",
        foc_frame.width,
        foc_frame.height,
        &foc_frame.pixels,
    )
    .expect("focused button golden check");
    assert!(
        focused_report.passed,
        "focused button golden regressed: {focused_report:?}"
    );
    let focus_delta = compare_rgba(
        foc_frame.width,
        foc_frame.height,
        &unf_frame.pixels,
        &foc_frame.pixels,
        GoldenPolicy::Exact,
    );
    assert!(
        !focus_delta.passed && focus_delta.differing_pixels > 0,
        "focused button must visually differ from unfocused state"
    );

    set_theme_mode(ThemeMode::Dark);
}
