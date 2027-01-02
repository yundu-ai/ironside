use crate::geometry::{Insets, Size};
use crate::viewport::TargetPlatform;

use super::{
    DisplayInfo, EdgeToEdgeMode, HapticFeedbackKind, KeyboardInsets, PlatformCapabilities,
    SafeAreaInsets, ScreenOrientation, SystemAppearance, SystemBarStyle, SystemBarsConfig,
    TitleBarMode, WindowDecorations, WindowInsets,
};

#[test]
fn window_insets_aggregates_safe_area_and_keyboard_avoidance() {
    let insets = WindowInsets {
        status_bar: Insets::new(47.0, 0.0, 0.0, 0.0),
        navigation_bar: Insets::new(0.0, 0.0, 24.0, 0.0),
        home_indicator: Insets::new(0.0, 0.0, 34.0, 0.0),
        display_cutout: Insets::new(59.0, 12.0, 0.0, 12.0),
        system_gestures: Insets::new(0.0, 20.0, 0.0, 20.0),
        keyboard: KeyboardInsets::bottom(336.0),
        caption_bar: Insets::new(0.0, 0.0, 0.0, 0.0),
    };

    let safe = insets.safe_area();
    assert_eq!(safe, SafeAreaInsets::new(59.0, 12.0, 34.0, 12.0));
    assert_eq!(safe.horizontal(), 24.0);
    assert_eq!(safe.vertical(), 93.0);

    let effective = insets.effective_content_insets();
    assert_eq!(effective, Insets::new(59.0, 12.0, 336.0, 12.0));
}

#[test]
fn window_insets_sanitizes_negative_and_nan_values() {
    let dirty = WindowInsets {
        status_bar: Insets::new(-10.0, f32::NAN, f32::INFINITY, 5.0),
        keyboard: KeyboardInsets {
            insets: Insets::new(0.0, 0.0, -50.0, 0.0),
            visible: true,
            animation_progress: 2.5,
            animation_duration_ms: 250,
        },
        ..WindowInsets::ZERO
    };

    let clean = dirty.sanitized();
    assert_eq!(clean.status_bar, Insets::new(0.0, 0.0, 0.0, 5.0));
    assert!(!clean.keyboard.visible);
    assert_eq!(clean.keyboard.height(), 0.0);
    assert_eq!(clean.keyboard.animation_progress, 1.0);
}

#[test]
fn system_bars_and_decorations_defaults_and_presets() {
    let e2e = SystemBarsConfig::edge_to_edge();
    assert_eq!(e2e.edge_to_edge, EdgeToEdgeMode::Enabled);
    assert!(e2e.status_bar_visible);

    let imm = SystemBarsConfig::immersive();
    assert_eq!(imm.edge_to_edge, EdgeToEdgeMode::Immersive);
    assert!(!imm.status_bar_visible);
    assert!(imm.home_indicator_auto_hidden);
    assert_eq!(imm.status_bar_style, SystemBarStyle::LightContent);

    let dec = WindowDecorations::default();
    assert!(dec.visible);
    assert_eq!(dec.title_bar, TitleBarMode::Standard);

    let app = SystemAppearance::default();
    assert_eq!(app.font_scale, 1.0);
}

#[test]
fn display_orientation_haptics_and_platform_capabilities() {
    let d = DisplayInfo::primary(Size::new(393.0, 852.0), 3.0, 120.0);
    assert_eq!(d.orientation, ScreenOrientation::Portrait);
    assert_eq!(d.physical_size, Size::new(1179.0, 2556.0));
    assert_eq!(d.orientation.to_code(), 0);
    assert_eq!(
        ScreenOrientation::from_dimensions(852.0, 393.0).to_code(),
        1
    );

    for code in 0..=6 {
        let kind = HapticFeedbackKind::from_code(code).expect("valid haptic code");
        assert_eq!(kind.to_code(), code);
    }
    assert_eq!(HapticFeedbackKind::from_code(-1), None);
    assert_eq!(HapticFeedbackKind::from_code(7), None);

    let ios = PlatformCapabilities::for_platform(TargetPlatform::Ios);
    assert!(ios.system_bars && ios.edge_to_edge && ios.haptics && ios.hardware_zero_copy_media);
    assert!(!ios.system_tray);

    let mac = PlatformCapabilities::for_platform(TargetPlatform::MacOS);
    assert!(mac.multi_window && mac.system_tray && mac.global_hotkeys);
    assert!(!mac.soft_keyboard);
}
