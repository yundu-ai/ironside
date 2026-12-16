#[cfg(test)]
mod tests;

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use ironside_core::scene::ImageId;
use ironside_core::types::Error;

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

#[derive(Debug)]
struct CacheEntry<V> {
    value: V,
    byte_size: usize,
    last_used: u64,
}

#[derive(Debug)]
pub(crate) struct TextureCache<V> {
    entries: HashMap<ImageId, CacheEntry<V>>,
    max_entries: usize,
    max_bytes: usize,
    total_bytes: usize,
    clock: u64,
}

impl<V> TextureCache<V> {
    pub(crate) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            max_bytes,
            total_bytes: 0,
            clock: 0,
        }
    }

    pub(crate) fn set_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.max_entries = max_entries;
        self.max_bytes = max_bytes;
        self.evict_for_budget(0);
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(any(feature = "vector", test))]
    pub(crate) fn contains(&self, id: ImageId) -> bool {
        self.entries.contains_key(&id)
    }

    pub(crate) fn get(&self, id: ImageId) -> Option<&V> {
        self.entries.get(&id).map(|e| &e.value)
    }

    pub(crate) fn get_mut_and_touch(&mut self, id: ImageId) -> Option<&mut V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(&id)?;
        entry.last_used = tick;
        Some(&mut entry.value)
    }

    pub(crate) fn touch(&mut self, id: ImageId) -> Option<&V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(&id)?;
        entry.last_used = tick;
        Some(&entry.value)
    }

    pub(crate) fn insert(&mut self, id: ImageId, value: V, byte_size: usize) -> Vec<ImageId> {
        if let Some(old) = self.entries.remove(&id) {
            self.total_bytes = self.total_bytes.saturating_sub(old.byte_size);
        }
        if self.max_entries == 0 {
            return Vec::new();
        }

        let evicted = self.evict_for_budget(byte_size);
        let tick = self.next_tick();
        self.total_bytes = self.total_bytes.saturating_add(byte_size);
        self.entries.insert(
            id,
            CacheEntry {
                value,
                byte_size,
                last_used: tick,
            },
        );
        evicted
    }

    pub(crate) fn remove(&mut self, id: ImageId) -> Option<V> {
        let old = self.entries.remove(&id)?;
        self.total_bytes = self.total_bytes.saturating_sub(old.byte_size);
        Some(old.value)
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(ImageId) -> bool) {
        let mut new_total = 0usize;
        self.entries.retain(|&id, entry| {
            let kept = keep(id);
            if kept {
                new_total = new_total.saturating_add(entry.byte_size);
            }
            kept
        });
        self.total_bytes = new_total;
    }

    fn evict_for_budget(&mut self, incoming_bytes: usize) -> Vec<ImageId> {
        let mut evicted = Vec::new();
        let target_max_entries = if incoming_bytes > 0 {
            self.max_entries.saturating_sub(1)
        } else {
            self.max_entries
        };
        while !self.entries.is_empty()
            && (self.entries.len() > target_max_entries
                || (self.max_bytes > 0 && self.total_bytes + incoming_bytes > self.max_bytes))
        {
            let Some((&oldest_id, _)) =
                self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_id) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.byte_size);
                evicted.push(oldest_id);
            }
        }
        evicted
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }
}

struct GpuTextureEntry {
    width: u32,
    height: u32,
    premultiplied: bool,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

pub(crate) struct ImagePipelineState {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    cache: TextureCache<GpuTextureEntry>,
}

impl ImagePipelineState {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        target_format: wgpu::TextureFormat,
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
            bind_group_layouts: &[&bind_group_layout],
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
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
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
        let byte_size = validate_rgba8(width, height, rgba)?;

        if let Some(existing) = self.cache.get_mut_and_touch(id)
            && existing.width == width
            && existing.height == height
        {
            existing.premultiplied = premultiplied;
            write_rgba_texture(queue, &existing.texture, width, height, rgba);
            return Ok(Vec::new());
        }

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
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        write_rgba_texture(queue, &texture, width, height, rgba);

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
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
        });

        let evicted = self.cache.insert(
            id,
            GpuTextureEntry {
                width,
                height,
                premultiplied,
                texture,
                bind_group,
            },
            byte_size,
        );
        Ok(evicted)
    }

    pub(crate) fn touch_premultiplied(&mut self, id: ImageId) -> Option<bool> {
        self.cache.touch(id).map(|entry| entry.premultiplied)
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
