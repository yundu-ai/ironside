//! Dual-plane hardware `NV12` (8-bit 4:2:0) and `P010` (10-bit HDR 4:2:0) YUV fragment shader
//! pipeline supporting BT.709 / BT.2020 color matrices, Limited / Full ranges, verified Apple
//! Metal `IOSurface` zero-copy import, and explicit CPU upload fallback on other platforms
//! (ADR-0031, ADR-0053).

mod descriptor;

use ironside_core::scene::ImageId;
use ironside_core::types::Error;

pub use descriptor::{YuvColorRange, YuvColorSpace, YuvFormat, YuvFrameDescriptor};
pub(crate) use descriptor::{YuvInstance, validate_yuv_planes};

use super::external::{
    ExternalTextureHandle, ExternalTextureImportMode, ExternalTextureReleaseGuard,
    attempt_zero_copy_yuv_hal,
};
use super::{DEFAULT_MAX_TEXTURE_BYTES, DEFAULT_MAX_TEXTURES, TextureCache};

pub(crate) const YUV_WGSL_SOURCE: &str = include_str!("shader.wgsl");

// Field order ensures `bind_group` and GPU plane textures drop before `release_guard` fires.
struct GpuYuvEntry {
    descriptor: YuvFrameDescriptor,
    bind_group: wgpu::BindGroup,
    y_texture: wgpu::Texture,
    uv_texture: wgpu::Texture,
    release_guard: ExternalTextureReleaseGuard,
}

pub(crate) struct YuvPipelineState {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    cache: TextureCache<GpuYuvEntry>,
}

impl YuvPipelineState {
    pub(crate) fn new(
        device: &wgpu::Device,
        clip_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
        pipeline_cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ironside-yuv-shader"),
            source: wgpu::ShaderSource::Wgsl(YUV_WGSL_SOURCE.into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ironside-yuv-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-yuv-bgl"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ironside-yuv-pl"),
            bind_group_layouts: &[clip_bgl, &bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ironside-yuv-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_yuv"),
                buffers: &[YuvInstance::layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_yuv"),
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

    pub(crate) fn cached_count(&self) -> usize {
        self.cache.len()
    }

    pub(crate) fn cached_bytes(&self) -> usize {
        self.cache.total_bytes()
    }

    /// Imports a bi-planar `NV12` / `P010` external hardware handle via verified Apple Metal
    /// `IOSurface` zero-copy HAL on macOS/iOS, or reports explicit CPU upload fallback with a
    /// structured [`super::ExternalTextureFallbackReason`] on other platforms (ADR-0053).
    pub(crate) fn import_external_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: ImageId,
        descriptor: YuvFrameDescriptor,
        handle: ExternalTextureHandle,
        fallback_planes: Option<(&[u8], &[u8])>,
    ) -> Result<ExternalTextureImportMode, Error> {
        let (platform, handle_w, handle_h, native_id, _premultiplied, release_guard) =
            handle.into_parts();
        if handle_w != descriptor.width || handle_h != descriptor.height {
            drop(release_guard);
            return Err(Error::RenderError(format!(
                "YUV handle dimensions {handle_w}x{handle_h} do not match descriptor {}x{}",
                descriptor.width, descriptor.height
            )));
        }

        let effective_desc = descriptor.with_platform(platform);
        let fallback_reason =
            match attempt_zero_copy_yuv_hal(device, platform, native_id, effective_desc) {
                Ok((y_texture, uv_texture)) => {
                    let bind_group = self.create_yuv_bind_group(device, &y_texture, &uv_texture);
                    let total_bytes = effective_desc.byte_budget();
                    let _ = self.cache.insert(
                        id,
                        GpuYuvEntry {
                            descriptor: effective_desc,
                            bind_group,
                            y_texture,
                            uv_texture,
                            release_guard,
                        },
                        total_bytes,
                    );
                    return Ok(ExternalTextureImportMode::ZeroCopyHardware);
                }
                Err(reason) => reason,
            };

        let Some((y_plane, uv_plane)) = fallback_planes else {
            drop(release_guard);
            return Err(Error::RenderError(format!(
                "explicit YUV upload fallback required for {platform:?} (tier: {:?}, reason: {fallback_reason}) and no fallback_planes were provided",
                platform.zero_copy_tier()
            )));
        };

        let _ = self.upload_frame(
            device,
            queue,
            id,
            effective_desc,
            y_plane,
            uv_plane,
            release_guard,
        )?;
        Ok(ExternalTextureImportMode::UploadFallback(fallback_reason))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn upload_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: ImageId,
        desc: YuvFrameDescriptor,
        y_plane: &[u8],
        uv_plane: &[u8],
        release_guard: ExternalTextureReleaseGuard,
    ) -> Result<Vec<ImageId>, Error> {
        let (chroma_w, chroma_h, total_bytes) = match validate_yuv_planes(desc, y_plane, uv_plane) {
            Ok(ok) => ok,
            Err(err) => {
                drop(release_guard);
                return Err(err);
            }
        };

        let (y_fmt, uv_fmt, y_bpp, uv_bpp) = match desc.format {
            YuvFormat::Nv12 => (
                wgpu::TextureFormat::R8Unorm,
                wgpu::TextureFormat::Rg8Unorm,
                1u32,
                2u32,
            ),
            YuvFormat::P010 => (
                wgpu::TextureFormat::Rg8Unorm,
                wgpu::TextureFormat::Rgba8Unorm,
                2u32,
                4u32,
            ),
        };

        if let Some(existing) = self.cache.get_mut_and_touch(id)
            && existing.descriptor.width == desc.width
            && existing.descriptor.height == desc.height
            && existing.descriptor.format == desc.format
            && existing
                .y_texture
                .usage()
                .contains(wgpu::TextureUsages::COPY_DST)
            && existing
                .uv_texture
                .usage()
                .contains(wgpu::TextureUsages::COPY_DST)
        {
            write_plane(
                queue,
                &existing.y_texture,
                desc.width,
                desc.height,
                y_bpp,
                y_plane,
            );
            write_plane(
                queue,
                &existing.uv_texture,
                chroma_w,
                chroma_h,
                uv_bpp,
                uv_plane,
            );
            existing.descriptor = desc;
            existing.release_guard = release_guard;
            return Ok(Vec::new());
        }

        let y_texture =
            create_plane_texture(device, "ironside-yuv-y", desc.width, desc.height, y_fmt);
        let uv_texture =
            create_plane_texture(device, "ironside-yuv-uv", chroma_w, chroma_h, uv_fmt);
        write_plane(queue, &y_texture, desc.width, desc.height, y_bpp, y_plane);
        write_plane(queue, &uv_texture, chroma_w, chroma_h, uv_bpp, uv_plane);

        let bind_group = self.create_yuv_bind_group(device, &y_texture, &uv_texture);
        let evicted = self.cache.insert(
            id,
            GpuYuvEntry {
                descriptor: desc,
                bind_group,
                y_texture,
                uv_texture,
                release_guard,
            },
            total_bytes,
        );
        Ok(evicted)
    }

    fn create_yuv_bind_group(
        &self,
        device: &wgpu::Device,
        y_texture: &wgpu::Texture,
        uv_texture: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let y_view = y_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uv_view = uv_texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ironside-yuv-bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&y_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&uv_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    pub(crate) fn touch_descriptor(&mut self, id: ImageId) -> Option<YuvFrameDescriptor> {
        self.cache.touch(id).map(|entry| entry.descriptor)
    }

    pub(crate) fn bind_group(&self, id: ImageId) -> Option<&wgpu::BindGroup> {
        self.cache.get(id).map(|entry| &entry.bind_group)
    }

    pub(crate) fn share_release_guard(&self, id: ImageId) -> Option<ExternalTextureReleaseGuard> {
        self.cache
            .get(id)
            .map(|entry| entry.release_guard.share_for_gpu_submission())
    }

    pub(crate) fn remove(&mut self, id: ImageId) -> bool {
        self.cache.remove(id).is_some()
    }

    pub(crate) fn clear(&mut self) {
        self.cache.retain(|_| false);
    }
}

fn create_plane_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_plane(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
    data: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * bytes_per_pixel),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
