//! Opt-in extended blend PSO warm-up and startup compilation policy (ADR-0051, ADR-0053).
//!
//! By default, [`GpuRenderer`] eagerly compiles only the [`CORE_PIPELINE_COUNT`] core pipelines
//! during initialization, while the 8 extended blend pipelines (`Multiply`, `Screen`, `Darken`,
//! `Lighten` for rect and vector passes) remain lazily compiled on first use.
//!
//! Per ADR-0051 and ADR-0053, platform hosts must **not** blindly pre-warm extended blend
//! pipelines on every default startup path; instead, hosts decide whether to call
//! [`GpuRenderer::warm_up_pipelines`] based on measured cold-start latency, memory overhead, and
//! first-use blend-jank telemetry on the target device.

use super::super::GpuRenderer;

/// Number of core pipelines compiled eagerly during [`GpuRenderer`] construction:
/// `rect_alpha`, `vector_alpha`, `glyph_mask`, `glyph_color`, `image`, `yuv`, `blur`,
/// `composite`, and `backdrop`.
pub const CORE_PIPELINE_COUNT: usize = 9;

/// Summary report returned by [`GpuRenderer::warm_up_pipelines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineWarmupReport {
    /// Core pipelines already compiled at renderer startup (rect, vector, glyph mask/color,
    /// image, YUV, blur, composite, backdrop).
    pub core_pipelines: usize,
    /// Extended pipelines newly compiled during this warm-up invocation (`0` when already warm).
    pub newly_compiled: usize,
    /// Total number of compiled pipelines ready after warm-up (`core_pipelines + extended`).
    pub total_pipelines: usize,
    /// Whether the pipeline cache snapshot was persisted to disk after warm-up.
    pub cache_persisted: bool,
    /// Wall-clock duration of this warm-up call in microseconds.
    pub elapsed_us: u64,
}

impl PipelineWarmupReport {
    /// Returns `true` when every pipeline was already compiled prior to this call.
    pub const fn was_already_warm(&self) -> bool {
        self.newly_compiled == 0
    }
}

impl GpuRenderer {
    /// Opt-in extended blend PSO warm-up: eagerly compiles all remaining extended blend pipelines
    /// (`Multiply`, `Screen`, `Darken`, `Lighten` for both rect and vector passes) alongside the
    /// [`CORE_PIPELINE_COUNT`] core pipelines compiled at renderer construction (`rect_alpha`,
    /// `vector_alpha`, `glyph_mask`, `glyph_color`, `image`, `yuv`, `blur`, `composite`,
    /// `backdrop`), and persists the updated `PipelineCache` snapshot to disk.
    ///
    /// # Host Startup Policy (ADR-0051 / ADR-0053)
    ///
    /// Core pipelines are always created during [`GpuRenderer`] initialization, whereas extended
    /// blend pipelines compile lazily on first use by default. Platform hosts should opt into
    /// calling `warm_up_pipelines()` only when measured target-device cold-start, memory, and
    /// first-use blend-jank profiles justify paying the upfront compilation cost.
    ///
    /// Calling this method multiple times is strictly idempotent: subsequent calls compile zero
    /// new pipelines (`report.newly_compiled == 0`) and perform zero redundant disk writes.
    pub fn warm_up_pipelines(&mut self) -> PipelineWarmupReport {
        #[cfg(not(target_arch = "wasm32"))]
        let start = std::time::Instant::now();

        let newly_compiled = self.blended_pipelines.warm_up_extended(
            &self.device,
            &self.shader,
            self.clip_pool.bind_group_layout(),
            self.vector_grad_pool.bind_group_layout(),
            self.target_format,
            self.sample_count,
            self.pipeline_cache_session.wgpu_cache(),
        );

        let cache_persisted = if newly_compiled > 0 {
            let metrics = self.pipeline_cache_session.persist_snapshot();
            let wrote = metrics.persisted_write;
            self.pipeline_cache_metrics = metrics;
            wrote
        } else {
            false
        };

        #[cfg(not(target_arch = "wasm32"))]
        let elapsed_us = start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        #[cfg(target_arch = "wasm32")]
        let elapsed_us = 0;

        PipelineWarmupReport {
            core_pipelines: CORE_PIPELINE_COUNT,
            newly_compiled,
            total_pipelines: CORE_PIPELINE_COUNT + self.blended_pipelines.compiled_extended_count(),
            cache_persisted,
            elapsed_us,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::pipeline::BlendMode;

    #[test]
    fn warmup_report_constants_and_idempotency_flag() {
        let expected_extended = BlendMode::EXTENDED.len() * 2;
        assert_eq!(expected_extended, 8);
        let cold = PipelineWarmupReport {
            core_pipelines: CORE_PIPELINE_COUNT,
            newly_compiled: expected_extended,
            total_pipelines: CORE_PIPELINE_COUNT + expected_extended,
            cache_persisted: true,
            elapsed_us: 1200,
        };
        assert!(!cold.was_already_warm());
        assert_eq!(cold.total_pipelines, 17);

        let warm = PipelineWarmupReport {
            core_pipelines: CORE_PIPELINE_COUNT,
            newly_compiled: 0,
            total_pipelines: CORE_PIPELINE_COUNT + expected_extended,
            cache_persisted: false,
            elapsed_us: 1,
        };
        assert!(warm.was_already_warm());
    }
}
