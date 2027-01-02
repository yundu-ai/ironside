use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{FontWeight, LayoutDirection, Style};
use ironside_render_gpu::GpuRenderer;
use ironside_render_software::SoftwareRenderer;
use ironside_testing::{EMBEDDED_TEST_FONT_TTF, GoldenPolicy};
use ironside_widget::{Badge, Button, ProgressBar, StyledNode, Tone, col, row, text};

const EMBEDDED_FONT_FAMILY: &str = "Tuffy";
pub(crate) const MATRIX_WIDTH: f32 = 200.0;
pub(crate) const MATRIX_HEIGHT: f32 = 128.0;
pub(crate) const TERMINAL_COLS: usize = 56;
pub(crate) const TERMINAL_ROWS: usize = 28;

/// Serializes visual golden tests that touch process-global `ThemeMode` / `SharedFontRegistry`.
pub(crate) static RENDER_LOCK: Mutex<()> = Mutex::new(());

pub(crate) struct StandardControlMatrixFixture {
    pub(crate) title: &'static str,
    pub(crate) badge_label: &'static str,
    pub(crate) badge_tone: Tone,
    pub(crate) button_label: &'static str,
    pub(crate) direction: LayoutDirection,
    pub(crate) disabled_btn: bool,
    pub(crate) progress: f32,
    pub(crate) safe_area_top: f32,
    pub(crate) terminal_compact: bool,
}

impl StandardControlMatrixFixture {
    pub(crate) fn matrix_case(
        direction: LayoutDirection,
        disabled_btn: bool,
        safe_area_top: f32,
    ) -> Self {
        Self {
            title: "Ironside UI",
            badge_label: "AA",
            badge_tone: Tone::Success,
            button_label: if disabled_btn { "Disabled" } else { "Confirm" },
            direction,
            disabled_btn,
            progress: 0.65,
            safe_area_top,
            terminal_compact: false,
        }
    }

    pub(crate) fn terminal_case(
        direction: LayoutDirection,
        disabled_btn: bool,
        safe_area_top: f32,
    ) -> Self {
        Self {
            terminal_compact: true,
            ..Self::matrix_case(direction, disabled_btn, safe_area_top)
        }
    }
}

impl Component for StandardControlMatrixFixture {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let (pad_top, pad_x, pad_bottom, gap, bar_w) = if self.terminal_compact {
            let safe_rows = if self.safe_area_top > 0.0 { 1.0 } else { 0.0 };
            (1.0 + safe_rows, 1.0, 1.0, 1.0, 24.0)
        } else {
            (10.0 + self.safe_area_top, 12.0, 10.0, 8.0, 150.0)
        };

        let header = row([
            text(self.title).title_md(),
            WidgetNode::component(Badge::new(self.badge_label).tone(self.badge_tone)),
        ])
        .items_center()
        .gap(gap);

        let btn = WidgetNode::component(Button::new(self.button_label).disabled(self.disabled_btn));
        let prog = WidgetNode::component(ProgressBar::determinate(self.progress).width(bar_w));

        col([header, btn, prog]).surface().style_with(
            Style::empty()
                .direction(self.direction)
                .padding(Insets::new(pad_top, pad_x, pad_bottom, pad_x))
                .gap(gap),
        )
    }
}

pub(crate) fn goldens_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("goldens")
}

pub(crate) fn failure_dir(subdir: &str) -> PathBuf {
    std::env::temp_dir()
        .join("ironside_visual_golden_failures")
        .join(subdir)
}

/// Pins every `DrawCall::Text` / `DrawCall::RichText` in `scene` to the embedded public-domain
/// `Tuffy` TrueType font so CPU software and GPU text shaping never drift with host OS system fonts.
pub(crate) fn pin_scene_to_embedded_font(scene: &mut RenderScene) {
    for modifiers in scene.iter_text_modifiers_mut() {
        modifiers.bold = false;
    }
    let text_indices: Vec<usize> = scene
        .draw_calls
        .iter()
        .enumerate()
        .filter_map(|(idx, call)| {
            matches!(call, DrawCall::Text { .. } | DrawCall::RichText { .. }).then_some(idx)
        })
        .collect();
    for idx in text_indices {
        let mut style = scene.text_style_for(idx).cloned().unwrap_or_default();
        style.font_family = Some(EMBEDDED_FONT_FAMILY.to_string());
        style.font_weight = Some(FontWeight::Normal);
        style.box_width = None;
        scene.set_text_style(idx, style);
    }
}

pub(crate) fn software_baseline_policy() -> GoldenPolicy {
    // SoftwareRenderer is pure Rust CPU rasterization (`tiny-skia` + `swash`).
    // Use strict byte-exact identity on the canonical platform/arch, and ultra-tight perceptual
    // verification across differing CPU SIMD backends if ever needed.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        GoldenPolicy::Exact
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        GoldenPolicy::Perceptual {
            max_delta_e: 1.5,
            max_diff_pixel_ratio: 0.002,
            min_ssim: 0.999,
        }
    }
}

pub(crate) fn new_software_renderer() -> SoftwareRenderer {
    let mut sw = SoftwareRenderer::new_without_system_fonts();
    sw.register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    sw
}

pub(crate) fn new_gpu_renderer() -> GpuRenderer {
    let mut gpu = GpuRenderer::new_headless().expect("headless Metal/DX12/wgpu adapter available");
    gpu.use_isolated_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    gpu
}
