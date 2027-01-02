use ironside_render_gpu::{CosmicTextMeasurer, SharedFontRegistry};
use ironside_testing::EMBEDDED_TEST_FONT_TTF;

#[derive(Debug, Clone, Copy)]
pub(crate) struct LatencyStats {
    pub(crate) p50_us: f64,
    pub(crate) p95_us: f64,
    pub(crate) p99_us: f64,
    pub(crate) mean_us: f64,
    pub(crate) samples: usize,
}

pub(crate) fn summarize_ns(mut samples_ns: Vec<u128>) -> LatencyStats {
    assert!(!samples_ns.is_empty());
    samples_ns.sort_unstable();
    let n = samples_ns.len();
    let pct = |p: usize| -> f64 {
        let idx = ((n - 1) * p) / 100;
        (samples_ns[idx] as f64) / 1_000.0
    };
    let sum: u128 = samples_ns.iter().copied().sum();
    LatencyStats {
        p50_us: pct(50),
        p95_us: pct(95),
        p99_us: pct(99),
        mean_us: (sum as f64) / (n as f64) / 1_000.0,
        samples: n,
    }
}

pub(crate) fn new_cosmic_measurer() -> CosmicTextMeasurer {
    let registry = SharedFontRegistry::new();
    registry.register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    CosmicTextMeasurer::with_registry(registry)
}
