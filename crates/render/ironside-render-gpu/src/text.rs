use std::cell::RefCell;
use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Wrap,
};
use ironside_geometry::{Point, Size};
use ironside_layout::{MonospaceTextMeasurer, TextMeasurer};
use ironside_style::{Color, Style};

const DEFAULT_FONT_SIZE: f32 = 14.0;
const LINE_HEIGHT_RATIO: f32 = 1.4;
const ATLAS_SIZE: u32 = 1024;

/// 基于 `cosmic-text` 的桌面端文本尺寸测量器。
///
/// 优先加载操作系统已安装字体，并支持通过 [`CosmicTextMeasurer::with_font_bytes`] 注册额外或兜底字体；
/// 若运行环境（如精简无头容器）未安装任何系统字体，自动回退至确定性比例测量以保证稳定。
pub struct CosmicTextMeasurer {
    font_system: RefCell<FontSystem>,
    fingerprint: u64,
}

impl CosmicTextMeasurer {
    /// 创建加载系统字体的桌面文本测量器。
    pub fn new() -> Self {
        Self {
            font_system: RefCell::new(FontSystem::new()),
            fingerprint: 0x434F_534D_4943_0001,
        }
    }

    /// 额外注册一份内存字体数据（TTF / OTF）作为补充或兜底字体。
    pub fn with_font_bytes(mut self, bytes: Vec<u8>) -> Self {
        let len = bytes.len() as u64;
        self.font_system.get_mut().db_mut().load_font_data(bytes);
        self.fingerprint = self.fingerprint.wrapping_mul(31).wrapping_add(len);
        self
    }

    /// 返回已加载到字体数据库中的字面数量。
    pub fn font_face_count(&self) -> usize {
        self.font_system.borrow().db().len()
    }
}

impl Default for CosmicTextMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasurer for CosmicTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(self.fingerprint)
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        let mut font_system = self.font_system.borrow_mut();
        if font_system.db().is_empty() {
            return MonospaceTextMeasurer::new().measure(text, style, max_width);
        }

        let font_size = sanitize_font_size(style.and_then(|s| s.font_size));
        let line_height = (font_size * LINE_HEIGHT_RATIO).ceil();
        let metrics = Metrics::new(font_size, line_height);

        let mut buffer = Buffer::new(&mut font_system, metrics);
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        buffer.set_wrap(
            &mut font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut font_system, wrap_width, None);
        buffer.set_text(
            &mut font_system,
            text,
            Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut font_system, false);

        let mut max_line_width: f32 = 0.0;
        let mut total_lines: usize = 0;
        for run in buffer.layout_runs() {
            max_line_width = max_line_width.max(run.line_w);
            total_lines += 1;
        }

        if total_lines == 0 {
            return Size::new(0.0, line_height);
        }

        Size::new(max_line_width.ceil(), (total_lines as f32) * line_height)
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct GlyphInstance {
    pub(crate) rect: [f32; 4],
    pub(crate) uv: [f32; 4],
    pub(crate) color: [f32; 4],
    pub(crate) viewport: [f32; 2],
}

impl GlyphInstance {
    pub(crate) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x2,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GlyphInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AtlasRegion {
    uv: [f32; 4],
    width: u32,
    height: u32,
    left: i32,
    top: i32,
}

/// 动态字形图集与文本光栅化器（支持系统字体 + 注册兜底字体 + 无系统字体容器内置位图回退）。
pub(crate) struct TextPipelineState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas_texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    glyph_cache: HashMap<CacheKey, Option<AtlasRegion>>,
    fallback_cache: HashMap<char, AtlasRegion>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_height: u32,
}

impl TextPipelineState {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ironside-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ironside-glyph-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ironside-glyph-bind-group-layout"),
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

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ironside-glyph-bind-group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ironside-glyph-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ironside-glyph-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_glyph"),
                buffers: &[GlyphInstance::layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_glyph"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            atlas_texture,
            bind_group,
            pipeline,
            glyph_cache: HashMap::new(),
            fallback_cache: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            shelf_height: 0,
        }
    }

    pub(crate) fn load_font_bytes(&mut self, bytes: Vec<u8>) {
        self.font_system.db_mut().load_font_data(bytes);
        self.glyph_cache.clear();
    }

    pub(crate) fn pipeline(&self) -> &wgpu::RenderPipeline {
        &self.pipeline
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_text(
        &mut self,
        queue: &wgpu::Queue,
        position: Point<f32>,
        text: &str,
        color: Color,
        font_size: f32,
        scale: f32,
        viewport: [f32; 2],
        max_width: Option<f32>,
    ) -> Vec<GlyphInstance> {
        if text.is_empty() || color.a == 0 {
            return Vec::new();
        }
        let rgba = [
            f32::from(color.r) / 255.0,
            f32::from(color.g) / 255.0,
            f32::from(color.b) / 255.0,
            f32::from(color.a) / 255.0,
        ];

        let logical_fs = sanitize_font_size(Some(font_size));
        if self.font_system.db().is_empty() {
            return self.prepare_fallback_bitmap_text(
                queue, position, text, rgba, logical_fs, scale, viewport,
            );
        }

        let phys_fs = (logical_fs * scale).max(1.0);
        let phys_lh = (logical_fs * LINE_HEIGHT_RATIO).ceil() * scale;
        let metrics = Metrics::new(phys_fs, phys_lh);

        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        let phys_wrap = max_width
            .filter(|w| w.is_finite())
            .map(|w| (w * scale).max(1.0));
        buffer.set_wrap(
            &mut self.font_system,
            if phys_wrap.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut self.font_system, phys_wrap, None);
        buffer.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);

        let origin_x = position.x * scale;
        let origin_y = position.y * scale;
        let mut instances = Vec::new();

        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let physical = glyph.physical((origin_x, origin_y), 1.0);
                let region = self.get_or_upload_glyph(queue, physical.cache_key);
                let Some(region) = region else {
                    continue;
                };
                let gx = (physical.x + region.left) as f32;
                let gy = (run.line_y.round() as i32 + physical.y - region.top) as f32;
                instances.push(GlyphInstance {
                    rect: [gx, gy, region.width as f32, region.height as f32],
                    uv: region.uv,
                    color: rgba,
                    viewport,
                });
            }
        }

        instances
    }

    fn get_or_upload_glyph(&mut self, queue: &wgpu::Queue, key: CacheKey) -> Option<AtlasRegion> {
        if let Some(cached) = self.glyph_cache.get(&key).copied() {
            return cached;
        }

        let image = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, key)?;
        let w = image.placement.width;
        let h = image.placement.height;
        if w == 0 || h == 0 {
            self.glyph_cache.insert(key, None);
            return None;
        }

        let alpha_bytes: Vec<u8> = match image.content {
            SwashContent::Mask => image.data,
            SwashContent::Color => image.data.chunks_exact(4).map(|px| px[3]).collect(),
            SwashContent::SubpixelMask => image
                .data
                .chunks_exact(4)
                .map(|px| ((u16::from(px[0]) + u16::from(px[1]) + u16::from(px[2])) / 3) as u8)
                .collect(),
        };

        let region = self.upload_bitmap(
            queue,
            w,
            h,
            image.placement.left,
            image.placement.top,
            &alpha_bytes,
        );
        self.glyph_cache.insert(key, region);
        region
    }

    fn upload_bitmap(
        &mut self,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        left: i32,
        top: i32,
        data: &[u8],
    ) -> Option<AtlasRegion> {
        if width + 2 > ATLAS_SIZE || height + 2 > ATLAS_SIZE {
            return None;
        }

        if self.cursor_x + width + 1 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y = self.cursor_y.saturating_add(self.shelf_height + 1);
            self.shelf_height = 0;
        }
        if self.cursor_y + height + 1 >= ATLAS_SIZE {
            // 图集满时重置货架（简易 LRU 替代，保证长运行不崩溃）
            self.glyph_cache.clear();
            self.fallback_cache.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_height = 0;
        }

        let x = self.cursor_x;
        let y = self.cursor_y;
        self.cursor_x += width + 1;
        self.shelf_height = self.shelf_height.max(height);

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        let inv = 1.0 / (ATLAS_SIZE as f32);
        Some(AtlasRegion {
            uv: [
                x as f32 * inv,
                y as f32 * inv,
                (x + width) as f32 * inv,
                (y + height) as f32 * inv,
            ],
            width,
            height,
            left,
            top,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_fallback_bitmap_text(
        &mut self,
        queue: &wgpu::Queue,
        position: Point<f32>,
        text: &str,
        rgba: [f32; 4],
        logical_fs: f32,
        scale: f32,
        viewport: [f32; 2],
    ) -> Vec<GlyphInstance> {
        // 无系统字体环境下为非空白字符上传最小实心块位图，保证 CI 无头文本像素验证稳定。
        let cell_w = (logical_fs * 0.6 * scale).max(2.0);
        let cell_h = (logical_fs * scale).max(2.0);
        let line_h = (logical_fs * LINE_HEIGHT_RATIO * scale).max(cell_h);
        let mut instances = Vec::new();

        for (line_idx, line) in text.split('\n').enumerate() {
            let y = position.y * scale + (line_idx as f32) * line_h;
            let mut x = position.x * scale;
            for ch in line.chars() {
                if !ch.is_whitespace() {
                    let region = if let Some(cached) = self.fallback_cache.get(&ch).copied() {
                        Some(cached)
                    } else {
                        let bitmap = [255u8; 4 * 6];
                        let uploaded = self.upload_bitmap(queue, 4, 6, 0, 0, &bitmap);
                        if let Some(r) = uploaded {
                            self.fallback_cache.insert(ch, r);
                        }
                        uploaded
                    };
                    if let Some(region) = region {
                        instances.push(GlyphInstance {
                            rect: [x, y, cell_w * 0.8, cell_h * 0.8],
                            uv: region.uv,
                            color: rgba,
                            viewport,
                        });
                    }
                }
                x += cell_w;
            }
        }
        instances
    }
}

fn sanitize_font_size(font_size: Option<f32>) -> f32 {
    font_size
        .filter(|fs| fs.is_finite() && *fs > 0.0)
        .unwrap_or(DEFAULT_FONT_SIZE)
}
