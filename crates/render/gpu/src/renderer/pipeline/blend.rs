//! GPU blend modes and lazy/warmable pipeline cache for rect primitives and native vectors.
//!
//! Default [`BlendMode::Alpha`] pipelines are compiled eagerly at renderer startup, while extended
//! modes ([`BlendMode::Multiply`], [`BlendMode::Screen`], [`BlendMode::Darken`],
//! [`BlendMode::Lighten`]) are compiled lazily on first use or eagerly via
//! [`crate::GpuRenderer::warm_up_pipelines`].

use super::{create_rect_pipeline, create_vector_pipeline};

/// Hardware color blending mode supported by GPU rect and vector pipelines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    /// Standard Porter-Duff source-over alpha blending (`src * src_a + dst * (1 - src_a)`).
    #[default]
    Alpha,
    /// Multiplicative darkening (`src * dst + dst * (1 - src_a)`), exact `src * dst` for opaque
    /// sources in the render target's linear light space.
    Multiply,
    /// Screen lightening (`src * (1 - dst) + dst = src + dst - src * dst`).
    Screen,
    /// Component-wise minimum darkening (`min(src, dst)` in linear light space).
    Darken,
    /// Component-wise maximum lightening (`max(src, dst)` in linear light space).
    Lighten,
}

impl BlendMode {
    /// All extended (non-default) hardware blend modes.
    pub const EXTENDED: [Self; 4] = [Self::Multiply, Self::Screen, Self::Darken, Self::Lighten];

    /// Converts this mode into the corresponding fixed-function [`wgpu::BlendState`].
    pub(crate) const fn wgpu_blend_state(self) -> wgpu::BlendState {
        match self {
            Self::Alpha => wgpu::BlendState::ALPHA_BLENDING,
            Self::Multiply => wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Dst,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            Self::Screen => wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::OneMinusDst,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            Self::Darken => wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Min,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            Self::Lighten => wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Max,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
        }
    }

    pub(super) const fn label_suffix(self) -> &'static str {
        match self {
            Self::Alpha => "alpha",
            Self::Multiply => "multiply",
            Self::Screen => "screen",
            Self::Darken => "darken",
            Self::Lighten => "lighten",
        }
    }

    /// Resolves the active blend mode for `call_idx` from an override list (default `Alpha`).
    #[inline]
    pub(crate) fn for_call(overrides: &[(usize, Self)], call_idx: usize) -> Self {
        if overrides.is_empty() {
            return Self::Alpha;
        }
        overrides
            .iter()
            .rev()
            .find_map(|&(idx, mode)| (idx == call_idx).then_some(mode))
            .unwrap_or(Self::Alpha)
    }
}

/// Holds eager default (`Alpha`) and lazily compiled / pre-warmable extended
/// (`Multiply`, `Screen`, `Darken`, `Lighten`) render pipelines for rects and native GPU vectors.
pub(crate) struct BlendedPipelines {
    rect_alpha: wgpu::RenderPipeline,
    vector_alpha: wgpu::RenderPipeline,
    rect_multiply: Option<wgpu::RenderPipeline>,
    rect_screen: Option<wgpu::RenderPipeline>,
    rect_darken: Option<wgpu::RenderPipeline>,
    rect_lighten: Option<wgpu::RenderPipeline>,
    vector_multiply: Option<wgpu::RenderPipeline>,
    vector_screen: Option<wgpu::RenderPipeline>,
    vector_darken: Option<wgpu::RenderPipeline>,
    vector_lighten: Option<wgpu::RenderPipeline>,
}

impl BlendedPipelines {
    /// Creates the default `Alpha` rect and vector pipelines eagerly with zero extended overhead.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        grad_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let rect_alpha = create_rect_pipeline(
            device,
            shader,
            clip_bgl,
            target_format,
            sample_count,
            BlendMode::Alpha,
            pipeline_cache,
        );
        let vector_alpha = create_vector_pipeline(
            device,
            shader,
            clip_bgl,
            grad_bgl,
            target_format,
            sample_count,
            BlendMode::Alpha,
            pipeline_cache,
        );
        Self {
            rect_alpha,
            vector_alpha,
            rect_multiply: None,
            rect_screen: None,
            rect_darken: None,
            rect_lighten: None,
            vector_multiply: None,
            vector_screen: None,
            vector_darken: None,
            vector_lighten: None,
        }
    }

    /// Ensures the rect pipeline for `mode` is compiled (returns `true` if newly compiled).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ensure_rect(
        &mut self,
        mode: BlendMode,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> bool {
        let slot = match mode {
            BlendMode::Alpha => return false,
            BlendMode::Multiply => &mut self.rect_multiply,
            BlendMode::Screen => &mut self.rect_screen,
            BlendMode::Darken => &mut self.rect_darken,
            BlendMode::Lighten => &mut self.rect_lighten,
        };
        if slot.is_none() {
            *slot = Some(create_rect_pipeline(
                device,
                shader,
                clip_bgl,
                target_format,
                sample_count,
                mode,
                pipeline_cache,
            ));
            return true;
        }
        false
    }

    /// Ensures the vector pipeline for `mode` is compiled (returns `true` if newly compiled).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ensure_vector(
        &mut self,
        mode: BlendMode,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        grad_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> bool {
        let slot = match mode {
            BlendMode::Alpha => return false,
            BlendMode::Multiply => &mut self.vector_multiply,
            BlendMode::Screen => &mut self.vector_screen,
            BlendMode::Darken => &mut self.vector_darken,
            BlendMode::Lighten => &mut self.vector_lighten,
        };
        if slot.is_none() {
            *slot = Some(create_vector_pipeline(
                device,
                shader,
                clip_bgl,
                grad_bgl,
                target_format,
                sample_count,
                mode,
                pipeline_cache,
            ));
            return true;
        }
        false
    }

    /// Eagerly compiles every extended blend pipeline (rect + vector) and returns the count of
    /// newly compiled pipelines (`0` when already warm).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn warm_up_extended(
        &mut self,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        grad_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> usize {
        let mut compiled = 0usize;
        for mode in BlendMode::EXTENDED {
            if self.ensure_rect(
                mode,
                device,
                shader,
                clip_bgl,
                target_format,
                sample_count,
                pipeline_cache,
            ) {
                compiled += 1;
            }
            if self.ensure_vector(
                mode,
                device,
                shader,
                clip_bgl,
                grad_bgl,
                target_format,
                sample_count,
                pipeline_cache,
            ) {
                compiled += 1;
            }
        }
        compiled
    }

    /// Returns the compiled rect pipeline for `mode`, falling back to `Alpha` if uninitialized.
    pub(crate) fn rect_pipeline(&self, mode: BlendMode) -> &wgpu::RenderPipeline {
        match mode {
            BlendMode::Alpha => &self.rect_alpha,
            BlendMode::Multiply => self.rect_multiply.as_ref().unwrap_or(&self.rect_alpha),
            BlendMode::Screen => self.rect_screen.as_ref().unwrap_or(&self.rect_alpha),
            BlendMode::Darken => self.rect_darken.as_ref().unwrap_or(&self.rect_alpha),
            BlendMode::Lighten => self.rect_lighten.as_ref().unwrap_or(&self.rect_alpha),
        }
    }

    /// Returns the compiled vector pipeline for `mode`, falling back to `Alpha` if uninitialized.
    pub(crate) fn vector_pipeline(&self, mode: BlendMode) -> &wgpu::RenderPipeline {
        match mode {
            BlendMode::Alpha => &self.vector_alpha,
            BlendMode::Multiply => self.vector_multiply.as_ref().unwrap_or(&self.vector_alpha),
            BlendMode::Screen => self.vector_screen.as_ref().unwrap_or(&self.vector_alpha),
            BlendMode::Darken => self.vector_darken.as_ref().unwrap_or(&self.vector_alpha),
            BlendMode::Lighten => self.vector_lighten.as_ref().unwrap_or(&self.vector_alpha),
        }
    }

    /// Returns how many extended (`Multiply` / `Screen` / `Darken` / `Lighten`) pipelines have been compiled.
    pub(crate) fn compiled_extended_count(&self) -> usize {
        usize::from(self.rect_multiply.is_some())
            + usize::from(self.rect_screen.is_some())
            + usize::from(self.rect_darken.is_some())
            + usize::from(self.rect_lighten.is_some())
            + usize::from(self.vector_multiply.is_some())
            + usize::from(self.vector_screen.is_some())
            + usize::from(self.vector_darken.is_some())
            + usize::from(self.vector_lighten.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::BlendMode;

    #[test]
    fn blend_mode_states_and_override_resolution() {
        assert_eq!(BlendMode::default(), BlendMode::Alpha);
        assert_eq!(BlendMode::EXTENDED.len(), 4);
        assert_eq!(
            BlendMode::Alpha.wgpu_blend_state(),
            wgpu::BlendState::ALPHA_BLENDING
        );

        let mult = BlendMode::Multiply.wgpu_blend_state();
        assert_eq!(mult.color.src_factor, wgpu::BlendFactor::Dst);
        assert_eq!(mult.color.dst_factor, wgpu::BlendFactor::OneMinusSrcAlpha);
        assert_eq!(mult.color.operation, wgpu::BlendOperation::Add);

        let screen = BlendMode::Screen.wgpu_blend_state();
        assert_eq!(screen.color.src_factor, wgpu::BlendFactor::OneMinusDst);
        assert_eq!(screen.color.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(screen.color.operation, wgpu::BlendOperation::Add);

        let darken = BlendMode::Darken.wgpu_blend_state();
        assert_eq!(darken.color.src_factor, wgpu::BlendFactor::One);
        assert_eq!(darken.color.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(darken.color.operation, wgpu::BlendOperation::Min);

        let lighten = BlendMode::Lighten.wgpu_blend_state();
        assert_eq!(lighten.color.src_factor, wgpu::BlendFactor::One);
        assert_eq!(lighten.color.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(lighten.color.operation, wgpu::BlendOperation::Max);

        let overrides = [
            (1, BlendMode::Multiply),
            (2, BlendMode::Darken),
            (3, BlendMode::Lighten),
            (1, BlendMode::Screen),
        ];
        assert_eq!(BlendMode::for_call(&[], 1), BlendMode::Alpha);
        assert_eq!(BlendMode::for_call(&overrides, 0), BlendMode::Alpha);
        assert_eq!(BlendMode::for_call(&overrides, 1), BlendMode::Screen);
        assert_eq!(BlendMode::for_call(&overrides, 2), BlendMode::Darken);
        assert_eq!(BlendMode::for_call(&overrides, 3), BlendMode::Lighten);
    }
}
