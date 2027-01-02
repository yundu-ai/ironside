use ironside_core::geometry::Size;
use ironside_core::style::{Color, LayoutDirection};
use ironside_testing::{
    EMBEDDED_TEST_FONT_TTF, GoldenPolicy, GoldenStore, HarnessConfig, TestHarness, compare_rgba,
    verify_or_update_golden, verify_or_update_text_golden, write_diff_triad,
};
use ironside_widget::{ThemeMode, Tone, set_theme_mode};

use crate::support::{
    MATRIX_HEIGHT, MATRIX_WIDTH, RENDER_LOCK, StandardControlMatrixFixture, TERMINAL_COLS,
    TERMINAL_ROWS, failure_dir, goldens_dir, new_gpu_renderer, new_software_renderer,
    pin_scene_to_embedded_font,
};

#[test]
fn persisted_baselines_fail_loudly_when_missing_and_catch_real_ui_regressions() {
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut gpu = new_gpu_renderer();
    let mut sw = new_software_renderer();

    let baseline_dir = goldens_dir();
    let neg_fail_dir = failure_dir("negative_regression");
    let _ = std::fs::remove_dir_all(&neg_fail_dir);

    // 1. Missing baseline file must hard-fail when `update_baseline: false`.
    let missing_rgba = verify_or_update_golden(
        GoldenStore {
            baseline_dir: &baseline_dir,
            failure_dir: &neg_fail_dir,
            policy: GoldenPolicy::Exact,
            update_baseline: false,
        },
        "nonexistent_missing_baseline_sw",
        4,
        4,
        &[0u8; 64],
    );
    assert!(
        missing_rgba.is_err(),
        "missing RGBA baseline must return Err when update_baseline=false"
    );

    let missing_txt = verify_or_update_text_golden(
        &baseline_dir,
        &neg_fail_dir,
        "nonexistent_missing_baseline_term",
        "hello",
        false,
    );
    assert!(
        missing_txt.is_err(),
        "missing text baseline must return Err when update_baseline=false"
    );

    // 2. Real UI mutation rendered via SoftwareRenderer & GpuRenderer must fail against committed
    //    `dark_1x_ltr_sw.rgba` and `dark_1x_ltr_gpu.rgba` baselines.
    set_theme_mode(ThemeMode::Dark);
    let mutated_fixture = StandardControlMatrixFixture {
        title: "Ironside UI",
        badge_label: "ERR",
        badge_tone: Tone::Danger,
        button_label: "Cancel!",
        direction: LayoutDirection::Ltr,
        disabled_btn: false,
        progress: 0.15,
        safe_area_top: 10.0,
        terminal_compact: false,
    };
    let mutated_harness = TestHarness::mount_with_config(
        mutated_fixture,
        HarnessConfig::desktop(MATRIX_WIDTH, MATRIX_HEIGHT),
    );
    let mut mutated_scene = mutated_harness.scene();
    pin_scene_to_embedded_font(&mut mutated_scene);

    let mutated_sw = sw
        .render_to_rgba(&mutated_scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), 1.0)
        .expect("mutated software frame");
    let sw_neg = verify_or_update_golden(
        GoldenStore {
            baseline_dir: &baseline_dir,
            failure_dir: &neg_fail_dir,
            policy: GoldenPolicy::Exact,
            update_baseline: false,
        },
        "dark_1x_ltr_sw",
        mutated_sw.width,
        mutated_sw.height,
        &mutated_sw.pixels,
    )
    .expect("committed dark_1x_ltr_sw baseline must exist");
    assert!(
        !sw_neg.passed && sw_neg.differing_pixels > 0,
        "mutated UI must fail against committed Software baseline: {sw_neg:?}"
    );
    assert!(
        neg_fail_dir
            .join("dark_1x_ltr_sw_diff_heatmap.ppm")
            .exists(),
        "regression failure must emit diff heatmap triad artifact"
    );

    // 3. Even a single-pixel RGB tweak must fail exact match against committed Software baseline.
    let baseline_harness = TestHarness::mount_with_config(
        StandardControlMatrixFixture::matrix_case(LayoutDirection::Ltr, false, 0.0),
        HarnessConfig::desktop(MATRIX_WIDTH, MATRIX_HEIGHT),
    );
    let mut baseline_scene = baseline_harness.scene();
    pin_scene_to_embedded_font(&mut baseline_scene);
    let mut tweaked_sw = sw
        .render_to_rgba(&baseline_scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), 1.0)
        .expect("baseline software frame");
    tweaked_sw.pixels[0] = tweaked_sw.pixels[0].wrapping_add(5);
    let single_px_neg = verify_or_update_golden(
        GoldenStore {
            baseline_dir: &baseline_dir,
            failure_dir: &neg_fail_dir,
            policy: GoldenPolicy::Exact,
            update_baseline: false,
        },
        "dark_1x_ltr_sw",
        tweaked_sw.width,
        tweaked_sw.height,
        &tweaked_sw.pixels,
    )
    .expect("committed dark_1x_ltr_sw baseline must exist");
    assert!(
        !single_px_neg.passed && single_px_neg.differing_pixels >= 1,
        "single-pixel perturbation must fail Exact baseline verification: {single_px_neg:?}"
    );

    // 4. Real UI visual mutation must also fail perceptual `GoldenPolicy::gpu_cross_driver()`
    //    against committed `dark_1x_ltr_gpu.rgba`.
    let mutated_gpu = gpu
        .render_to_rgba(&mutated_scene, Size::new(MATRIX_WIDTH, MATRIX_HEIGHT), 1.0)
        .expect("mutated gpu frame");
    let gpu_neg = verify_or_update_golden(
        GoldenStore {
            baseline_dir: &baseline_dir,
            failure_dir: &neg_fail_dir,
            policy: GoldenPolicy::gpu_cross_driver(),
            update_baseline: false,
        },
        "dark_1x_ltr_gpu",
        mutated_gpu.width,
        mutated_gpu.height,
        &mutated_gpu.pixels,
    )
    .expect("committed dark_1x_ltr_gpu baseline must exist");
    assert!(
        !gpu_neg.passed,
        "mutated UI must fail against committed GPU baseline under gpu_cross_driver policy: {gpu_neg:?}"
    );

    // 5. Real Terminal text mutation must fail against committed `dark_1x_ltr_term.txt`.
    let mutated_term_harness = TestHarness::mount_with_config(
        StandardControlMatrixFixture {
            button_label: "Cancel!",
            ..StandardControlMatrixFixture::terminal_case(LayoutDirection::Ltr, false, 0.0)
        },
        HarnessConfig::terminal(TERMINAL_COLS, TERMINAL_ROWS),
    );
    let mutated_term = mutated_term_harness.render_terminal();
    let term_neg = verify_or_update_text_golden(
        &baseline_dir,
        &neg_fail_dir,
        "dark_1x_ltr_term",
        &mutated_term.plain_text,
        false,
    )
    .expect("committed dark_1x_ltr_term baseline must exist");
    assert!(
        !term_neg.passed && term_neg.expected_hash != term_neg.actual_hash,
        "mutated terminal UI must fail against committed terminal baseline: {term_neg:?}"
    );

    let _ = std::fs::remove_dir_all(&neg_fail_dir);
    set_theme_mode(ThemeMode::Dark);
}

#[test]
fn golden_comparator_catches_injected_regression_and_emits_diff_heatmap_triad() {
    let w = 32u32;
    let h = 32u32;
    let expected = [20u8, 40, 80, 255].repeat((w * h) as usize);
    let mut regressed = expected.clone();
    // Inject a visible red block regression (8x8 = 64 pixels -> 6.25% of frame).
    for y in 8..16 {
        for x in 8..16 {
            let off = ((y * w + x) * 4) as usize;
            regressed[off..off + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }

    let exact = compare_rgba(w, h, &expected, &regressed, GoldenPolicy::Exact);
    assert!(!exact.passed);
    assert_eq!(exact.differing_pixels, 64);

    let perceptual = compare_rgba(
        w,
        h,
        &expected,
        &regressed,
        GoldenPolicy::gpu_cross_driver(),
    );
    assert!(!perceptual.passed);
    assert!(perceptual.max_delta_e > 40.0);

    let out_dir = std::env::temp_dir().join("ironside_golden_triad_unit");
    let triad = write_diff_triad(&out_dir, "regression_case", w, h, &expected, &regressed)
        .expect("write diff triad artifacts");
    assert!(triad.expected.exists());
    assert!(triad.actual.exists());
    assert!(triad.diff_heatmap.exists());
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn embedded_test_font_is_valid_truetype_and_high_contrast_colors_pass_check() {
    assert!(EMBEDDED_TEST_FONT_TTF.len() > 10_000);
    // TrueType sfnt magic tag (0x00010000).
    assert_eq!(&EMBEDDED_TEST_FONT_TTF[0..4], &[0x00, 0x01, 0x00, 0x00]);
    let fg = Color::white();
    let bg = Color::rgb(15, 23, 42);
    assert!(ironside_devtools::contrast_ratio(fg, bg) > 15.0);
}
