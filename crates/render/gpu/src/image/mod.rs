pub(crate) mod android_ahb;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod apple_surface;
mod cache;
pub(crate) mod external;
pub(crate) mod linux_dmabuf;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod metal_iosurface;
#[cfg(test)]
mod tests;
pub(crate) mod windows_dxgi;
pub(crate) mod yuv;

use bytemuck::{Pod, Zeroable};
use ironside_core::scene::ImageId;
use ironside_core::types::Error;

pub(crate) use cache::TextureCache;
pub use external::{
    ExternalTextureFallbackReason, ExternalTextureHandle, ExternalTextureImportMode,
    ExternalTexturePlatform, ExternalTextureReleaseGuard, ExternalTextureZeroCopyTier,
};
pub(crate) use yuv::{YUV_WGSL_SOURCE, YuvInstance, YuvPipelineState};
pub use yuv::{YuvColorRange, YuvColorSpace, YuvFormat, YuvFrameDescriptor};

// Reserves bit 63 for internal vector raster textures, partitioned from external/media ImageId values.
pub(crate) const VECTOR_CACHE_ID_BIT: u64 = 1u64 << 63;

pub(crate) const DEFAULT_MAX_TEXTURES: usize = 128;
pub(crate) const DEFAULT_MAX_TEXTURE_BYTES: usize = 64 * 1024 * 1024;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct ImageInstance {
    pub(crate) rect: [f32; 4],
    pub(crate) uv: [f32; 4],
    pub(crate) params: [f32; 4],
}

impl ImageInstance {
    pub(crate) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ImageInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

pub(crate) fn validate_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<usize, Error> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba.len()) {
        return Err(Error::RenderError(format!(
            "invalid RGBA8 texture buffer: {width}x{height} requires {:?} bytes, got {}",
            expected,
            rgba.len()
        )));
    }
    Ok(rgba.len())
}

// Field order ensures `bind_group` and `texture` drop before `release_guard` runs.
struct GpuTextureEntry {
    width: u32,
    height: u32,
    premultiplied: bool,
    bind_group: wgpu::BindGroup,
    texture: wgpu::Texture,
    release_guard: Option<ExternalTextureReleaseGuard>,
}

pub(crate) struct ImagePipelineState {
    is_srgb: bool,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    cache: TextureCache<GpuTextureEntry>,
}

impl ImagePipelineState {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        clip_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ironside-image-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-image-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ironside-image-pipeline-layout"),
            bind_group_layouts: &[clip_bgl, &bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ironside-image-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_image"),
                buffers: &[ImageInstance::layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_image"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: sample_count,
                ..Default::default()
            },
            multiview: None,
            cache: pipeline_cache,
        });

        Self {
            is_srgb: target_format.is_srgb(),
            pipeline,
            bind_group_layout,
            sampler,
            cache: TextureCache::new(DEFAULT_MAX_TEXTURES, DEFAULT_MAX_TEXTURE_BYTES),
        }
    }

    pub(crate) fn pipeline(&self) -> &wgpu::RenderPipeline {
        &self.pipeline
    }

    pub(crate) fn set_cache_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.cache.set_limits(max_entries, max_bytes);
    }

    pub(crate) fn cached_texture_count(&self) -> usize {
        self.cache.len()
    }

    pub(crate) fn cached_texture_bytes(&self) -> usize {
        self.cache.total_bytes()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn upload_rgba(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
        premultiplied: bool,
    ) -> Result<Vec<ImageId>, Error> {
        self.upload_rgba_with_guard(device, queue, id, width, height, rgba, premultiplied, None)
    }

    pub(crate) fn import_external_rgba(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: ImageId,
        handle: ExternalTextureHandle,
        fallback_rgba: Option<&[u8]>,
    ) -> Result<ExternalTextureImportMode, Error> {
        let (platform, width, height, native_id, premultiplied, release_guard) =
            handle.into_parts();
        let use_srgb = self.is_srgb && !premultiplied;

        let fallback_reason = match external::attempt_zero_copy_rgba_hal(
            device, platform, native_id, width, height, use_srgb,
        ) {
            Ok(texture) => {
                let byte_size = (width as usize)
                    .saturating_mul(height as usize)
                    .saturating_mul(4);
                let bind_group = self.create_texture_bind_group(device, &texture);
                let _ = self.cache.insert(
                    id,
                    GpuTextureEntry {
                        width,
                        height,
                        premultiplied,
                        bind_group,
                        texture,
                        release_guard: Some(release_guard),
                    },
                    byte_size,
                );
                return Ok(ExternalTextureImportMode::ZeroCopyHardware);
            }
            Err(reason) => reason,
        };

        let Some(rgba) = fallback_rgba else {
            drop(release_guard);
            return Err(Error::RenderError(format!(
                "explicit RGBA8 upload fallback required for {platform:?} (tier: {:?}, reason: {fallback_reason}) and no fallback_rgba buffer was provided",
                platform.zero_copy_tier()
            )));
        };

        let _ = self.upload_rgba_with_guard(
            device,
            queue,
            id,
            width,
            height,
            rgba,
            premultiplied,
            Some(release_guard),
        )?;
        Ok(ExternalTextureImportMode::UploadFallback(fallback_reason))
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_rgba_with_guard(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
        premultiplied: bool,
        release_guard: Option<ExternalTextureReleaseGuard>,
    ) -> Result<Vec<ImageId>, Error> {
        let byte_size = match validate_rgba8(width, height, rgba) {
            Ok(len) => len,
            Err(err) => {
                drop(release_guard);
                return Err(err);
            }
        };

        if let Some(existing) = self.cache.get_mut_and_touch(id)
            && existing.width == width
            && existing.height == height
            && existing.premultiplied == premultiplied
            && existing
                .texture
                .usage()
                .contains(wgpu::TextureUsages::COPY_DST)
        {
            write_rgba_texture(queue, &existing.texture, width, height, rgba);
            existing.release_guard = release_guard;
            return Ok(Vec::new());
        }

        let texture_format = if self.is_srgb && !premultiplied {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ironside-rgba-texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        write_rgba_texture(queue, &texture, width, height, rgba);

        let bind_group = self.create_texture_bind_group(device, &texture);
        let evicted = self.cache.insert(
            id,
            GpuTextureEntry {
                width,
                height,
                premultiplied,
                texture,
                bind_group,
                release_guard,
            },
            byte_size,
        );
        Ok(evicted)
    }

    fn create_texture_bind_group(
        &self,
        device: &wgpu::Device,
        texture: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ironside-rgba-bind-group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    pub(crate) fn touch_premultiplied(&mut self, id: ImageId) -> Option<bool> {
        self.cache.touch(id).map(|entry| entry.premultiplied)
    }

    pub(crate) fn share_release_guard(&self, id: ImageId) -> Option<ExternalTextureReleaseGuard> {
        self.cache
            .get(id)
            .and_then(|entry| entry.release_guard.as_ref())
            .map(ExternalTextureReleaseGuard::share_for_gpu_submission)
    }

    pub(crate) fn bind_group(&self, id: ImageId) -> Option<&wgpu::BindGroup> {
        self.cache.get(id).map(|entry| &entry.bind_group)
    }

    #[cfg(feature = "vector")]
    pub(crate) fn contains(&self, id: ImageId) -> bool {
        self.cache.contains(id)
    }

    pub(crate) fn remove(&mut self, id: ImageId) -> bool {
        self.cache.remove(id).is_some()
    }

    pub(crate) fn clear_external(&mut self) {
        self.cache.retain(|id| (id.0 & VECTOR_CACHE_ID_BIT) != 0);
    }
}

fn write_rgba_texture(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    rgba: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
