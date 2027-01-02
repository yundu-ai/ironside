use ironside_render_gpu::{CosmicTextMeasurer, SharedFontRegistry};
use ironside_testing::EMBEDDED_TEST_FONT_TTF;

pub(crate) fn new_cosmic_measurer() -> CosmicTextMeasurer {
    let registry = SharedFontRegistry::new();
    registry.register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    CosmicTextMeasurer::with_registry(registry)
}

pub(crate) fn percentile_us(sorted: &[u128], pct: usize) -> u128 {
    assert!(!sorted.is_empty());
    let idx = ((sorted.len() - 1) * pct) / 100;
    sorted[idx]
}
